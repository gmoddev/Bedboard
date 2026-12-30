"""Build and test a matched Windows dashboard and Forge companion."""
import argparse
import hashlib
import json
import os
import re
from pathlib import Path
import shutil
import subprocess
import sys
import tomllib
import zipfile

Root = Path(__file__).resolve().parent
Version = tomllib.loads((Root / "Cargo.toml").read_text(encoding="utf8"))["workspace"]["package"]["version"]
Mod = f"BedboardLink-{Version}-forge-1.8.9.jar"


def Digest(Data):
    return hashlib.sha256(Data).hexdigest()


def Manifest(Files):
    return "".join(f"{Digest(Data)}  {Name}\n" for Name, Data in sorted(Files.items())).encode("ascii")


def VerifyPair(App, Jar):
    with zipfile.ZipFile(Jar) as Z:
        Metadata = json.loads(Z.read("mcmod.info"))[0]
        if Metadata["version"] != Version or Metadata["mcversion"] != "1.8.9" or not Metadata["clientSideOnly"]:
            raise ValueError("Unexpected companion version")
        if Z.testzip() or Digest(App.read_bytes()).encode("ascii") not in Z.read("com/qck/bedboard/Launch.class"):
            raise ValueError("Dashboard and companion do not match")
        for Name in Z.namelist():
            if Name in ("mcmod.info", "META-INF/MANIFEST.MF"):
                continue
            if not Name.startswith("com/qck/bedboard/") or not Name.endswith(".class"):
                raise ValueError("Unexpected file in companion")
            if Z.read(Name)[:8] != bytes.fromhex("cafebabe00000034"):
                raise ValueError("Expected Java 8 class files")


def Package(App, Jar, Out):
    Files = {
        "Bedboard.exe": App.read_bytes(),
        Mod: Jar.read_bytes(),
        "INSTALL.txt": (Root / "docs/INSTALL.txt").read_bytes(),
        "THIRD_PARTY_NOTICES.txt": (Root / "THIRD_PARTY_NOTICES.txt").read_bytes(),
    }
    Files["SHA256SUMS.txt"] = Manifest(Files)
    Archive = Out / f"Bedboard-{Version}-Windows-x64.zip"
    with zipfile.ZipFile(Archive, "w") as Z:
        for Name, Data in sorted(Files.items()):
            Z.writestr(zipfile.ZipInfo(Name), Data, compress_type=zipfile.ZIP_DEFLATED, compresslevel=6)
    with zipfile.ZipFile(Archive) as Z:
        if Z.testzip() or Files != {Name: Z.read(Name) for Name in Z.namelist()}:
            raise ValueError("Release archive did not verify")
    (Out / "SHA256SUMS.txt").write_bytes(Manifest({Archive.name: Archive.read_bytes()}))
    print("[Bedboard:Package]", Archive.name, Digest(Archive.read_bytes()))


def Main():
    Parser = argparse.ArgumentParser(description=__doc__)
    Client = Parser.add_mutually_exclusive_group()
    Client.add_argument("--service-host", help="Build a pair pinned to one HTTPS service hostname")
    Client.add_argument("--development-api", action="store_true", help="Enable the developer-only stats client")
    Parser.add_argument("--test-service", action="store_true", help="Exercise both clients with disposable databases")
    Parser.add_argument("--test-launch", action="store_true", help="Check auto-launch in an isolated Windows service session")
    Parser.add_argument("--cache", type=Path, default=Root / "Link/.cache")
    Parser.add_argument("--out", type=Path, default=Root / "out")
    Args = Parser.parse_args()
    if sys.platform != "win32" or sys.maxsize < 2**32:
        Parser.error("Use 64-bit Python on Windows x64.")
    for Program in ("cargo", "java", "javac", os.environ.get("RC", "rc.exe")):
        if not shutil.which(Program):
            Parser.error(f"Missing build tool: {Program}")

    if Args.test_service and Args.service_host != "stats.example.invalid":
        Parser.error("--test-service requires --service-host stats.example.invalid")
    if Args.service_host is not None:
        Labels = Args.service_host.split(".")
        if (len(Args.service_host) > 253 or len(Labels) < 2 or not re.fullmatch(r"[a-z]{2,63}", Labels[-1])
                or not all(re.fullmatch(r"[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?", Label) for Label in Labels)):
            Parser.error("Use a lowercase DNS name without a scheme, path or port.")
    Mode = "Hosted" if Args.service_host else "Development" if Args.development_api else "Local"
    Cache = Args.cache.resolve()
    Target = Path(os.environ.get("CARGO_TARGET_DIR", Root / "target")).resolve() / Mode
    Out = Args.out.resolve() / Mode
    Build = Target / "Link"
    Captures = Target / "Checks"
    Staging = Target / "Fixtures"
    for Folder in (Out, Build, Captures, Staging):
        Folder.mkdir(parents=True, exist_ok=True)
    Env = {K: V for K, V in os.environ.items() if not K.upper().startswith("BEDBOARD_")}
    if Args.service_host:
        Env["BEDBOARD_SERVICE_HOST"] = Args.service_host
    Env["CARGO_TARGET_DIR"] = str(Target)
    CargoHome = Path(Env.get("CARGO_HOME", Path.home() / ".cargo")).resolve()
    Flags = ["-Ctarget-feature=+crt-static", "-Clink-arg=/Brepro", "-Clink-arg=/PDBALTPATH:%_PDB%"]
    for Folder, Alias in [(Target, "target"), (CargoHome, "cargo"), (Root, "bedboard")]:
        Flags.append(f"--remap-path-prefix={Folder}={Alias}")
    Env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(Flags)
    Profile = ["--release", "--locked"]
    if Args.service_host:
        Profile.extend(["--features", "hosted"])
    if Args.development_api:
        Profile.extend(["--features", "development-api"])

    def Run(*Command, Environment=Env):
        Result = subprocess.run([str(Arg) for Arg in Command], cwd=Root, env=Environment,
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                creationflags=subprocess.CREATE_NO_WINDOW | subprocess.BELOW_NORMAL_PRIORITY_CLASS)
        print(Result.stdout.decode("utf8", errors="replace").rstrip(), flush=True)
        Result.check_returncode()

    Run("cargo", "build", "--bin", "Bedboard", *Profile)
    App = Target / "release" / "Bedboard.exe"
    Jar = Staging / Mod
    Run(sys.executable, "-B", Root / "Link/Build.py", "--cache", Cache, "--build", Build,
        "--output", Staging, "--dashboard", App, *(["--test-launch"] if Args.test_launch else []))
    VerifyPair(App, Jar)
    Env["BEDBOARD_FRAME"] = str(Staging / "ExampleFrame.json")
    Env["BEDBOARD_PROBE_CP"] = os.pathsep.join(map(str, (Build / "TestProbe.jar", Jar, Cache / "gson.jar")))
    Run("cargo", "test", "-p", "bedboard", "-p", "bedboard-shared", "-p", "qck-native-app", "--all-targets", *Profile)
    if Args.test_service:
        Result = subprocess.run(["cargo", "test", "-p", "bedboard", "--bin", "Bedboard", "--no-run",
                                 "--message-format=json", *Profile], env=Env, cwd=Root, check=True,
                                stdout=subprocess.PIPE, creationflags=subprocess.CREATE_NO_WINDOW)
        Tests = [Item["executable"] for Line in Result.stdout.splitlines() if (Item := json.loads(Line)).get("executable")
                 and Item["target"]["name"] == "Bedboard" and Item["profile"]["test"]]
        if len(Tests) != 1:
            raise RuntimeError("Expected one dashboard test executable")
        ServiceEnv = dict(Env, CARGO_TARGET_DIR=str(Target.parent))
        ServiceEnv.pop("CARGO_ENCODED_RUSTFLAGS", None)
        Run(sys.executable, "-B", Root / "Infrastructure/Test.py", "--clients", Tests[0],
            Env["BEDBOARD_PROBE_CP"], Environment=ServiceEnv)
        print("[Bedboard:Test] Verified Link and desktop pairing, renewal, lookup, backups and logout through the gateway.")
    Report = Captures / "Smoke.txt"
    Report.unlink(missing_ok=True)
    Run(App, "--smoke-test", "--capture-dir", Captures)
    Summary = Report.read_text(encoding="utf8")
    if not Summary.startswith("Passed "):
        raise RuntimeError("Dashboard checks failed")
    print("[Bedboard:UI]", Summary)
    for File in (App, Jar):
        shutil.copyfile(File, Out / File.name)
    VerifyPair(Out / App.name, Out / Jar.name)
    if Mode == "Local":
        Package(Out / App.name, Out / Jar.name, Out)


if __name__ == "__main__":
    Main()
