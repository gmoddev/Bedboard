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

The first build downloads Rust crates and the Java dependencies used to compile against Forge 11.15.1.2318. Cargo uses the committed lockfile. The companion builder checks each downloaded JAR against [Dependencies.sha256](../Link/Dependencies.sha256). Its Minecraft and Forge classes stay in the build cache.

The repository includes the NativeAppKit modules used by Bedboard. No separate toolkit checkout is required.

## Paired service build

Use this build only with a gateway you operate or trust. Specify the same lowercase DNS hostname as the gateway, without a scheme, port or path. The example hostname is reserved and will not connect.

```powershell
python -B Build.py --service-host stats.example.invalid
```

The matched executable and JAR are written to `out\Hosted`. This option includes the account page and the Link approval key. Neither client needs a Hypixel key. Access and refresh credentials stay in memory and are cleared when the session ends. The desktop and Link communicate separately with the gateway over HTTPS on port 443. Rebuild both files when changing the hostname.

The default and developer builds omit the game sign-in adapter. `--service-host` and `--development-api` are mutually exclusive. Only the default local build generates a distribution ZIP.

## Development API

No key is included and there is currently no hosted stats service. The default build omits the HTTP client and does not load developer credentials. It uses fictional data in **Preview match**.

The optional `development-api` feature is for developers working on their own registered project. Read the [Hypixel API policy](https://developer.hypixel.net/policies/) before enabling it.

```powershell
python -B Build.py --development-api
```

This writes a separate pair to `out\Development` without creating a distribution ZIP. Only this build exposes the key field under **Settings → Dev API**. Keep keys out of source files, scripts, issue reports and downloads. Never ask players to supply one.

The development client requests a single profile on a user action and caches successful lookups for four hours. Match updates and combat notifications do not trigger API requests. If a lookup fails, use **Retry** to try again.

## Gateway

The root Cargo workspace contains `bedboard`, `qck-native-app`, `bedboard-shared` and `bedboard-backend`. `Build.py` tests the client packages. Use `cargo test --locked -p bedboard-backend` for the backend unit tests and `python -B Infrastructure/Test.py` for its complete suite with disposable PostgreSQL and Redis. See the [operator guide](../Infrastructure/README.md) for Docker requirements, HTTPS checks and deployment.

## Verification

For a paired Windows build with Docker available, run the cross-client contract as well.

~~~powershell
python -B Build.py --service-host stats.example.invalid --test-service
~~~

This starts a temporary gateway on loopback, uses the packaged Link JAR to request and verify a fictional identity, and hands the ticket to the Windows client through the real TCP listener. The test exercises both role renewals, a profile lookup, account copies and sign-out. Its HTTP fixtures are compiled only into test executables.

The tests use sample roster frames and fictional responses. They require no account, API key or Minecraft session. The UI tests create a separate Windows desktop and check keyboard navigation, control placement and rendering across window sizes and display scales.

On a dedicated Windows worker running in Session 0, add `--test-launch` to exercise automatic startup and reconnection in a temporary profile. This additional test starts a dashboard process and closes only the test window.

To check a downloaded archive, run `Get-FileHash -Algorithm SHA256` on the ZIP and compare the result with the release’s `SHA256SUMS.txt`. The archive also contains checksums for the extracted files.

### Live compatibility check

The automated suite tests Forge discovery, local frame delivery, the pairing protocol and fictional upstream replies. It cannot establish Lunar compatibility with a live Minecraft session. Before distributing a paired build, validate the following on a separate test profile with the intended service.

1. Keep upstream stats disabled. Join Hypixel, open Account and cancel a pairing request. Confirm that the local board keeps updating.
2. Pair again and confirm with the in-game key. Expect **Paired** with stats paused. A failed or expired attempt must keep local play available.
3. Sign out, switch account and reconnect. Confirm the old identity and profiles have cleared. Disconnect the service and check local roster updates again.
4. After project approval, an operator can manually verify one requested profile, the shared cache and the quota. Keep live data and credentials private.
