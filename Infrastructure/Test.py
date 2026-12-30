"""Run the gateway contract with disposable databases and no external account."""
import argparse
import os
from pathlib import Path
import secrets
import subprocess
import time

Root = Path(__file__).resolve().parents[1]


def Main():
    Parser = argparse.ArgumentParser(description=__doc__)
    Parser.add_argument("--clients", nargs=2, metavar=("DESKTOP_TEST", "LINK_PROBE_CLASSPATH"))
    Args = Parser.parse_args()
    Processes = []
    Env = {Key: Value for Key, Value in os.environ.items() if not Key.startswith("BEDBOARD_")}
    Prefix = Env.get("TEST_CONTAINER_PREFIX", "bedboard") + "-test-" + secrets.token_hex(5)
    Pg = secrets.token_hex(24)
    Redis = secrets.token_hex(24)

    def Docker(*Args, Check=True):
        Process = subprocess.run(["docker", *Args], env=Env, check=Check, stdout=subprocess.PIPE,
                                 stderr=subprocess.PIPE, text=True)
        return Process.stdout.strip() if Process.returncode == 0 else None

    def Start(Name, Port, Image, Options, Command, Health):
        Name = Prefix + "-" + Name
        Id = Docker("run", "-d", "--rm", "--label", "bedboard.test=true", "--name", Name,
                    "-p", f"127.0.0.1::{Port}", "--memory", "256m", "--cpus", "1", *Options, Image, *Command)
        Processes.append(Id)
        for _ in range(60):
            if Docker("exec", Id, *Health, Check=False) is not None:
                Address = Docker("port", Id, f"{Port}/tcp")
                if not Address.startswith("127.0.0.1:"):
                    raise RuntimeError("Expected a private test port")
                return Address
            time.sleep(0.5)
        raise RuntimeError("Test service unavailable")

    try:
        Env["POSTGRES_PASSWORD"] = Pg
        Env["REDISCLI_AUTH"] = Redis
        Database = Start("postgres", 5432, "postgres:17-alpine",
                         ["--tmpfs", "/var/lib/postgresql/data", "-e", "POSTGRES_PASSWORD"], [],
                         ["pg_isready", "-h", "127.0.0.1", "-U", "postgres"])
        Cache = Start("redis", 6379, "redis:7.4-alpine", ["--tmpfs", "/data", "-e", "REDISCLI_AUTH"],
                      ["sh", "-c", """printf 'requirepass %s\\n' "$REDISCLI_AUTH" | redis-server - --save ''"""],
                      ["redis-cli", "ping"])
        Env.pop("POSTGRES_PASSWORD")
        Env.pop("REDISCLI_AUTH")
        Env["BEDBOARD_TEST_POSTGRES"] = f"postgresql://postgres:{Pg}@{Database}/postgres"
        Env["BEDBOARD_TEST_REDIS"] = f"redis://:{Redis}@{Cache}/0"
        Filters = []
        if Args.clients:
            Env["BEDBOARD_TEST_CLIENT"], Env["BEDBOARD_PROBE_CP"] = Args.clients
        else:
            Filters = ["--skip", "PairedWindowsClients"]
        Result = subprocess.run(["cargo", "test", "--locked", "-p", "bedboard-backend", "--", "--include-ignored",
                                 "--test-threads=1", "--format", "pretty", *Filters], cwd=Root, env=Env,
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        Report = Result.stdout.decode("utf8", errors="replace")
        print(Report.rstrip(), flush=True)
        Result.check_returncode()
        if Args.clients and "test Tests::PairedWindowsClients ... ok" not in Report:
            raise RuntimeError("Missing Windows client test result")
    finally:
        for Id in reversed(Processes):
            Docker("rm", "-f", Id, Check=False)


if __name__ == "__main__":
    Main()
