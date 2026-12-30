"""Exercise the Linux image, reverse proxy and private stores on ephemeral loopback ports."""
from http.client import HTTPResponse
from contextlib import contextmanager
import json
import os
import re
from pathlib import Path
import secrets
import shutil
import socket
import ssl
import subprocess
import tempfile
import time

import Configure


@contextmanager
def Sandbox(Project):
    # Docker Desktop needs the inherited sandbox ACL to mount test-only files.
    Base = Path(tempfile.gettempdir()).resolve()
    if not re.fullmatch(r"[a-z0-9-]+-smoke-[a-f0-9]{10}", Project):
        raise ValueError("Unexpected test project name")
    Work = Base / Project
    Work.mkdir()
    try:
        yield Work
    finally:
        if Work.resolve() != Work or Work.parent != Base:
            raise RuntimeError("Unexpected test folder")
        for Secret in (Work / ".runtime").glob("*"):
            Secret.chmod(0o600)
        shutil.rmtree(Work)


def Main():
    Host = "stats.example.invalid"
    Env = {Name: Value for Name, Value in os.environ.items() if not Name.startswith("BEDBOARD_")}
    Env.update(BEDBOARD_HOST=Host, BEDBOARD_IMAGE=os.environ.get("BEDBOARD_IMAGE", "bedboard-gateway:local"),
               BEDBOARD_HTTP_PORT="127.0.0.1:", BEDBOARD_HTTPS_PORT="127.0.0.1:")
    Project = Env.get("TEST_CONTAINER_PREFIX", "bedboard") + "-smoke-" + secrets.token_hex(5)
    with Sandbox(Project) as Work:
        for File in ["compose.yaml", "stats.yaml", "Init.sh", "Caddyfile"]:
            shutil.copyfile(Configure.Root / File, Work / File)
        Pathname = Work / "Caddyfile"
        Config = Pathname.read_text(encoding="ascii")
        Pathname.write_text(Config.replace("https://{$BEDBOARD_HOST} {", "https://{$BEDBOARD_HOST} {\n    tls internal"),
                            encoding="ascii", newline="\n")
        Configure.Prepare(Work / ".runtime", Disposable=True)

        def Compose(*Args, Check=True):
            Process = subprocess.run(["docker", "compose", "-p", Project, *Args], cwd=Work, env=Env,
                                     stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
            if Check and Process.returncode:
                Summary = re.sub(r"[A-Za-z0-9_-]{28,}", "[redacted]", Process.stderr.strip().splitlines()[-1] if Process.stderr.strip() else "")
                raise RuntimeError(f"Compose {Args[0]} failed with exit code {Process.returncode}. {Summary}")
            return Process.stdout.strip() if Process.returncode == 0 else None

        def Request(Path, Body=None, Status=200):
            Context = ssl.create_default_context(cafile=str(Work / "issuer.crt"))
            with socket.create_connection(("127.0.0.1", Port), timeout=6) as Raw:
                with Context.wrap_socket(Raw, server_hostname=Host) as Channel:
                    Data = json.dumps(Body).encode() if Body else b""
                    Method = "POST" if Body else "GET"
                    Head = (f"{Method} {Path} HTTP/1.1\r\nHost: {Host}\r\nConnection: close\r\n"
                            f"Content-Type: application/json\r\nContent-Length: {len(Data)}\r\n\r\n")
                    Channel.sendall(Head.encode() + Data)
                    with HTTPResponse(Channel) as Response:
                        Response.begin()
                        if Response.status != Status or "no-store" not in Response.getheader("Cache-Control", ""):
                            raise RuntimeError(f"Unexpected gateway status {Response.status}")
                        return json.loads(Response.read(4096))

        try:
            Compose("config", "--quiet")
            Compose("up", "-d", "--no-build", "--wait", "--wait-timeout", "90")
            Address = Compose("port", "proxy", "443")
            if not Address.startswith("127.0.0.1:"):
                raise RuntimeError("Expected a private test port")
            Port = int(Address.split(":")[1])
            for _ in range(30):
                if Compose("cp", "proxy:/data/caddy/pki/authorities/local/root.crt", "./issuer.crt",
                           Check=False) is not None:
                    break
                time.sleep(0.5)
            else:
                raise RuntimeError("The test proxy did not create a local issuer")
            if Request("/v1/config")["StatsEnabled"]:
                raise RuntimeError("Statistics unexpectedly enabled")
            Request("/v1/session", Status=401)
            Binding = secrets.token_hex(32)
            Account = secrets.token_hex(16)
            Proof = Request("/v1/auth/challenge", {"Account": Account, "Binding": Binding, "Name": "Juniper"})
            if Proof["ExpiresIn"] != 60:
                raise RuntimeError("Invalid proof lifetime")
            # Exercise the optional mount with a disposable, nonfunctional value.
            # Only public configuration is read. No profile or session lookup follows.
            Fixture = "fixture-" + secrets.token_hex(24)
            File = Work / ".runtime" / "HypixelKey"
            File.write_text(Fixture, encoding="ascii")
            File.chmod(0o444)
            Env.update(BEDBOARD_LIBRARY="1", BEDBOARD_BUDGET="1")
            Override = ["-f", "compose.yaml", "-f", "stats.yaml"]
            Compose(*Override, "config", "--quiet")
            Compose(*Override, "up", "-d", "--no-build", "--wait", "--wait-timeout", "60", "gateway")
            for _ in range(20):
                try:
                    Settings = Request("/v1/config")
                    if Settings["StatsEnabled"] and Settings["LibraryEnabled"]:
                        break
                except (OSError, RuntimeError):
                    pass
                time.sleep(0.5)
            else:
                raise RuntimeError("The optional service configuration did not activate")
            if Fixture in json.dumps(Settings):
                raise RuntimeError("Unexpected data in public configuration")
            Logs = Compose("logs", "--no-color")
            if any(Item in Logs for Item in (Proof["Challenge"], Account, Binding, "Juniper", Fixture)):
                raise RuntimeError("Unexpected request data in logs")
            print("[Bedboard:Test] Verified TLS, private gateway, authentication boundary, optional secret mount and redacted logs.")
        finally:
            Compose("down", "--volumes", "--timeout", "5")


if __name__ == "__main__":
    Main()
