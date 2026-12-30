"""Build and test the client mod with JDK 17. Only the mod classes go in the release JAR."""
import argparse
import hashlib
import json
import lzma
import os
import re
import shutil
from pathlib import Path
import subprocess
import tempfile
import time
import urllib.request
import zipfile

Root = Path(__file__).resolve().parent
Maven = "https://repo.maven.apache.org/maven2/"
ForgeVersion = "1.8.9-11.15.1.2318-1.8.9"
Sources = {
    'forge.jar': 'https://maven.minecraftforge.net/net/minecraftforge/forge/' + ForgeVersion + '/forge-' + ForgeVersion + '-universal.jar',
    'client.jar': 'https://piston-data.mojang.com/v1/objects/3870888a6c3d349d3771a3e9d16c9bf5e076b908/client.jar',
    'special.jar': Maven + 'net/md-5/SpecialSource/1.11.5/SpecialSource-1.11.5-shaded.jar',
    'guava.jar': Maven + 'com/google/guava/guava/17.0/guava-17.0.jar',
    'authlib.jar': 'https://libraries.minecraft.net/com/mojang/authlib/1.5.21/authlib-1.5.21.jar',
    'gson.jar': Maven + 'com/google/code/gson/gson/2.2.4/gson-2.2.4.jar',
    'commons-lang3.jar': Maven + 'org/apache/commons/commons-lang3/3.3.2/commons-lang3-3.3.2.jar',
    'log4j-api.jar': Maven + 'org/apache/logging/log4j/log4j-api/2.24.3/log4j-api-2.24.3.jar',
    'asm.jar': Maven + 'org/ow2/asm/asm-all/5.0.3/asm-all-5.0.3.jar',
    'launchwrapper.jar': 'https://libraries.minecraft.net/net/minecraft/launchwrapper/1.12/launchwrapper-1.12.jar',
}

def Checksums():
    Values = {}
    for Line in (Root / "Dependencies.sha256").read_text(encoding="ascii").splitlines():
        Digest, Name = Line.split()
        if Name in Values or len(Digest) != 64 or len(bytes.fromhex(Digest)) != 32:
            raise ValueError("Invalid dependency checksum")
        Values[Name] = Digest
    if Values.keys() != Sources.keys():
        raise ValueError("Dependency and checksum lists differ")
    return Values


Checks = Checksums()


def Digest(File):
    return hashlib.sha256(File.read_bytes()).hexdigest()


def Download(Cache):
    for Name, Url in Sources.items():
        Expected = Checks[Name]
        File = Cache / Name
        if File.is_file() and Digest(File) == Expected:
            continue
        print("[Bedboard:Build] Fetching", Name, flush=True)
        Request = urllib.request.Request(Url, headers={"User-Agent": "BedboardLink-Builder/1.0 (+Minecraft1.8.9)"})
        with urllib.request.urlopen(Request, timeout=40) as Response:
            Data = Response.read(24 * 1024 * 1024)
        if hashlib.sha256(Data).hexdigest() != Expected:
            raise RuntimeError(f"SHA-256 mismatch for {Name}")
        File.write_bytes(Data)


def Run(Directory, Command):
    Command = list(map(str, Command))
    print("[Bedboard:Build]", subprocess.list2cmdline(Command), flush=True)
    Started = time.monotonic()
    Result = subprocess.run(Command, cwd=Directory, timeout=90, stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT)
    print(Result.stdout.decode("utf8", errors="replace").rstrip(), flush=True)
    print(f"[Bedboard:Build] Exit {Result.returncode} in {time.monotonic() - Started:.2f}s", flush=True)
    Result.check_returncode()


def Runtime(Cache, Work):
    # Use Forge's own runtime mappings. The combined client classes stay in the build cache.
    Inputs = ["client.jar", "forge.jar", "special.jar"]
    Key = hashlib.sha256("".join(Checks[N] for N in Inputs).encode()).hexdigest()[:16]
    Mapped = Cache / f"api-srg-v2-{Key}.jar"
    Receipt = Mapped.with_suffix(".sha256")
    if Mapped.is_file() and Receipt.is_file() and Receipt.read_text() == Digest(Mapped):
        return Mapped
    Joined = Work / "Game.jar"
    Mapping = Work / "Forge.srg"
    with zipfile.ZipFile(Cache / "forge.jar") as Forge:
        Mapping.write_bytes(lzma.decompress(Forge.read("deobfuscation_data-1.8.9.lzma")))
    with zipfile.ZipFile(Joined, "w") as Target:
        for File in Inputs[:2]:
            with zipfile.ZipFile(Cache / File) as Jar:
                for Name in Jar.namelist():
                    if (Name.endswith(".class") or Name == "mcpmod.info") and Name not in Target.NameToInfo:
                        Target.writestr(Name, Jar.read(Name))
    Run(Work, ["java", "-XX:ActiveProcessorCount=1", "-Xmx480m", "-jar", Cache / "special.jar",
               "-i", Joined, "-m", Mapping, "-o", Mapped, "-q"])
    with zipfile.ZipFile(Mapped) as Jar:
        Jar.getinfo("net/minecraft/command/CommandBase.class")
        Jar.getinfo("net/minecraftforge/client/ClientCommandHandler.class")
    Receipt.write_text(Digest(Mapped), encoding="ascii")
    return Mapped


def Compile(Work, Kind, Classpath, Dashboard=None):
    Sources = sorted((Root / "src" / Kind / "java").rglob("*.java"))
    Host = os.environ.get("BEDBOARD_SERVICE_HOST", "")
    Factory = "null"
    if Host:
        if not re.fullmatch(r"[a-z0-9.-]{3,253}", Host):
            raise ValueError("Invalid service host")
        Source = "hosted" if Kind == "main" else "hostedTest"
        Sources.extend(sorted((Root / "src" / Source / "java").rglob("*.java")))
        Factory = "new Hosted()"
    if Kind == "main":
        Metadata = Work/"DashboardBuild.java"
        Metadata.write_text("package com.qck.bedboard; final class DashboardBuild {"
                            f'static final String Host="{Host}";'
                            f'static Link.Portal Portal(){{return {Factory};}}'
                            f'static final String Sha256="{Digest(Dashboard)}";'
                            f'static final long Size={Dashboard.stat().st_size}L;' + "}", encoding="ascii")
        Sources.append(Metadata)
    Classes = Work / Kind
    Classes.mkdir()
    Run(Work, ["javac", "-J-XX:ActiveProcessorCount=1", "-J-Xmx256m", "--release", "8", "-proc:none",
               "-Xlint:all,-path,-classfile", "-Werror", "-encoding", "UTF-8", "-cp", Classpath, "-d", Classes, *Sources])
    return Classes


def Package(Work, Classes):
    Metadata = (Root / "src/main/resources/mcmod.info").read_bytes()
    Mod = json.loads(Metadata)[0]
    Name = f"BedboardLink-{Mod['version']}-forge-{Mod['mcversion']}.jar"
    Entries = {
        "META-INF/MANIFEST.MF": b"Manifest-Version: 1.0\r\n\r\n",
        "mcmod.info": Metadata,
    }
    for File in Classes.rglob("*.class"):
        Path = File.relative_to(Classes).as_posix()
        Data = File.read_bytes()
        if not Path.startswith("com/qck/bedboard/") or Data[:8] != bytes.fromhex("cafebabe00000034"):
            raise ValueError(f"Unexpected class or bytecode version in {Path}")
        Entries[Path] = Data
    Jar = Work / Name
    with zipfile.ZipFile(Jar, "w") as Archive:
        for Path, Data in sorted(Entries.items()):
            Archive.writestr(zipfile.ZipInfo(Path), Data, compress_type=zipfile.ZIP_DEFLATED)
    with zipfile.ZipFile(Jar) as Archive:
        if Archive.testzip() or Archive.read("com/qck/bedboard/BedboardLink.class").find(Mod["version"].encode()) < 0:
            raise ValueError("Mod metadata mismatch")
    return Jar


def VerifyAutoLaunch(Work, Tests, Jar, Cache, Resume=None):
    """Start the packaged pair twice in a disposable profile on the non-interactive worker."""
    import ctypes as C
    from ctypes import wintypes as W
    Kernel, User = C.windll.kernel32, C.windll.user32
    Session = W.DWORD()
    if not Kernel.ProcessIdToSessionId(os.getpid(), C.byref(Session)) or Session.value != 0:
        raise RuntimeError("The auto-launch test requires the non-interactive worker session")
    User.FindWindowExW.argtypes = [W.HWND, W.HWND, W.LPCWSTR, W.LPCWSTR]
    User.FindWindowExW.restype = W.HWND
    User.GetWindowThreadProcessId.argtypes = [W.HWND, C.POINTER(W.DWORD)]
    User.PostMessageW.argtypes = [W.HWND, W.UINT, W.WPARAM, W.LPARAM]
    Kernel.OpenProcess.argtypes = [W.DWORD, W.BOOL, W.DWORD]
    Kernel.OpenProcess.restype = W.HANDLE
    Kernel.QueryFullProcessImageNameW.argtypes = [W.HANDLE, W.DWORD, W.LPWSTR, C.POINTER(W.DWORD)]
    Kernel.CloseHandle.argtypes = [W.HANDLE]
    Kernel.WaitForSingleObject.argtypes = [W.HANDLE, W.DWORD]
    Kernel.WaitForSingleObject.restype = W.DWORD
    Home = Work/"Fixture User"
    Local = Home/"AppData/Local"
    Mods = Home/".lunarclient/profiles/1.8/mods/forge-1.8.9"
    Mods.mkdir(parents=True)
    Local.mkdir(parents=True)
    Exe = Mods/"Bedboard.exe"
    shutil.copy2(Work/"Bedboard.exe", Exe)
    NewExe = Work/"Resume"/"Bedboard.exe"
    NewExe.parent.mkdir()
    shutil.copy2(Resume or Work/"Bedboard.exe", NewExe)
    shutil.copy2(Jar, Mods/Jar.name)
    (Work/"Probe.marker").write_bytes(b"fixture")

    def CloseTestWindow(Expected=Exe):
        # Match the class, title AND unique absolute process image. Never act
        # on any other dashboard, even if one is running on the same host.
        Window = None
        while True:
            Window = User.FindWindowExW(None, Window, "Qck.Bedboard.Window", "Bedboard")
            if not Window:
                return False
            Pid = W.DWORD()
            User.GetWindowThreadProcessId(Window, C.byref(Pid))
            Handle = Kernel.OpenProcess(0x100000 | 0x1000, False, Pid)
            if not Handle:
                continue
            try:
                Name = C.create_unicode_buffer(32768)
                Size = W.DWORD(len(Name))
                if not Kernel.QueryFullProcessImageNameW(Handle, 0, Name, C.byref(Size)) or Path(Name.value) != Expected:
                    continue
                if not User.PostMessageW(Window, 0x0010, 0, 0) or Kernel.WaitForSingleObject(Handle, 5000) != 0:
                    raise RuntimeError("The test dashboard did not exit cleanly")
                return True
            finally:
                Kernel.CloseHandle(Handle)

    Cp = os.pathsep.join(map(str, [Tests, Mods/Jar.name, Cache/"gson.jar"]))
    Command = ["java", "-XX:ActiveProcessorCount=1", "-Djava.awt.headless=true", "-Xmx96m", "-cp", Cp,
               "com.qck.bedboard.StartProbe", str(Mods/Jar.name)]
    Env = dict(os.environ, LOCALAPPDATA=str(Local), USERPROFILE=str(Home))
    with subprocess.Popen(Command, cwd=Work, env=Env, creationflags=subprocess.CREATE_NO_WINDOW) as Child:
        def Await(Name):
            End = time.monotonic()+16
            while not (Work/Name).is_file():
                if Child.poll() is not None or time.monotonic() > End:
                    raise RuntimeError(f"Missing test connection {Name}")
                time.sleep(0.05)
        try:
            for Index in (1, 2):
                Await(f"Ready{Index}")
                if not CloseTestWindow():
                    raise RuntimeError("Missing isolated app window")
                if Index == 1:
                    Await("Resume.ready")
                    App = subprocess.Popen([str(NewExe), "--resume"], cwd=Work, env=Env,
                                           creationflags=subprocess.CREATE_NO_WINDOW)
                    try:
                        Await("Resume.paired")
                        if not CloseTestWindow(NewExe) or App.wait(timeout=6):
                            raise RuntimeError("Resume did not exit cleanly")
                        print("[Bedboard:Test] Resumed the dashboard on the same Java connection and accepted live frames.", flush=True)
                    finally:
                        if App.poll() is None:
                            CloseTestWindow(NewExe)
                            App.wait(timeout=6)
            if Child.wait(timeout=12) or (Work/"Startup.passed").read_bytes() != b"\x01":
                raise RuntimeError("Launch test failed")
            print("[Bedboard:Test] Verified automatic launch, pairing and clean exit on two connections. No duplicate app or API lookup.", flush=True)
        finally:
            if Child.poll() is None:
                Child.terminate()
                Child.wait(timeout=5)
            CloseTestWindow()


def Main():
    Parser = argparse.ArgumentParser()
    Parser.add_argument("--test-launch", action="store_true",
                        help="Run the launch test in an isolated Windows service session.")
    Parser.add_argument("--dashboard", type=Path, required=True)
    Parser.add_argument("--cache", type=Path, default=Root / ".cache")
    Parser.add_argument("--build", type=Path, default=Root / "build")
    Parser.add_argument("--output", type=Path, default=Root / "artifacts")
    Args = Parser.parse_args()
    Cache, Build, Output = [P.resolve() for P in (Args.cache, Args.build, Args.output)]
    for Directory in (Cache, Build, Output):
        Directory.mkdir(parents=True, exist_ok=True)
    Download(Cache)
    with tempfile.TemporaryDirectory(dir=Build, prefix="Bedboard-") as Temp:
        Work = Path(Temp)
        Mapped = Runtime(Cache, Work)
        Libraries = [Cache / File for File in Sources if File not in ("client.jar", "forge.jar", "special.jar")]
        Classpath = os.pathsep.join(map(str, [Mapped, *Libraries]))
        Jar = Package(Work, Compile(Work, "main", Classpath, Args.dashboard))
        shutil.copy2(Args.dashboard, Work/"Bedboard.exe")
        with zipfile.ZipFile(Jar) as Z:
            if Digest(Args.dashboard).encode("ascii") not in Z.read("com/qck/bedboard/Launch.class"):
                raise ValueError("The launcher must be pinned to the built EXE")
        TestPath = str(Jar) + os.pathsep + Classpath
        Tests = Compile(Work, "test", TestPath)
        # The tests load the actual packaged mod, with fictional matches and no game window.
        Run(Work, ["java", "-XX:ActiveProcessorCount=1", "-Djava.awt.headless=true", "-Xmx256m", "-ea",
                   "-Dlog4j2.provider=org.apache.logging.log4j.simple.internal.SimpleProvider",
                   "-cp", str(Tests) + os.pathsep + TestPath, "com.qck.bedboard.ForgeTestLoader"])
        Hosted = bool(os.environ.get("BEDBOARD_SERVICE_HOST"))
        if Hosted:
            Run(Work, ["java", "-XX:ActiveProcessorCount=1", "-Djava.awt.headless=true", "-Xmx96m",
                       "-cp", str(Tests) + os.pathsep + TestPath, "com.qck.bedboard.HostedTest"])
        if Args.test_launch:
            VerifyAutoLaunch(Work, Tests, Jar, Cache)
        (Output / "ExampleFrame.json").write_bytes((Work / "ExampleFrame.json").read_bytes())
        with zipfile.ZipFile(Build / "TestProbe.jar", "w") as ProbeJar:
            for Name in ["BridgeProbe", "StartProbe"] + (["PairProbe", "ServiceProbe"] if Hosted else []):
                Probe = f"com/qck/bedboard/{Name}.class"
                ProbeJar.writestr(Probe, (Tests / Probe).read_bytes())
        (Output / Jar.name).write_bytes(Jar.read_bytes())
        print("[Bedboard:Build]", Digest(Jar), Jar.name)


if __name__ == "__main__":
    Main()
