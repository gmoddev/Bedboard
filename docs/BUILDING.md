# Building Bedboard

The Windows dashboard and Forge companion ship as a pair. The companion checks the size and SHA-256 digest of the dashboard before starting it. Rebuild both files whenever the executable changes.

## Requirements

- Windows x64 with the Visual Studio C++ build tools and Windows SDK
- Rust for `x86_64-pc-windows-msvc` with Cargo
- Python 3.11 or later, 64-bit
- JDK 17 with `java` and `javac` on PATH

Use an x64 developer shell with `rc.exe` on PATH, or point the `RC` environment variable at the Windows SDK resource compiler. The release was tested with Rust 1.98 and Python 3.12.

## Local build

From the repository root, run

```powershell
python -B Build.py
```

The script builds the Rust application, compiles the Forge companion for Java 8, then runs the Rust, Java and Windows UI tests. It writes the matched pair, a Windows ZIP and a checksum file to `out\Local`.

The first build downloads Rust crates and the Java dependencies used to compile against Forge 11.15.1.2318. Cargo uses the committed lockfile. The companion builder checks each downloaded JAR against [Dependencies.sha256](../Companion/Dependencies.sha256). Its Minecraft and Forge classes stay in the build cache.

The repository includes the NativeAppKit modules used by Bedboard. No separate toolkit checkout is required.

## Development API

No key is included and there is currently no hosted stats service. The default build omits the HTTP client and does not load developer credentials. It uses fictional data in **Preview match**.

The optional `development-api` feature is for developers working on their own registered project. Read the [Hypixel API policy](https://developer.hypixel.net/policies/) before enabling it.

```powershell
python -B Build.py --development-api
```

This writes a separate pair to `out\Development` without creating a distribution ZIP. Only this build exposes the key field under **Settings → Dev API**. Keep keys out of source files, scripts, issue reports and downloads. Never ask players to supply one.

The development client requests a single profile on a user action and caches successful lookups for four hours. Match updates and combat notifications do not trigger API requests. If a lookup fails, use **Retry** to try again.

## Verification

The tests use sample roster frames and fictional responses. They require no account, API key or Minecraft session. The UI tests create a separate Windows desktop and check keyboard navigation, control placement and rendering across window sizes and display scales.

On a dedicated Windows worker running in Session 0, add `--test-launch` to exercise automatic startup and reconnection in a temporary profile. This additional test starts a dashboard process and closes only the test window.

To check a downloaded archive, run `Get-FileHash -Algorithm SHA256` on the ZIP and compare the result with the release’s `SHA256SUMS.txt`. The archive also contains checksums for the extracted files.
