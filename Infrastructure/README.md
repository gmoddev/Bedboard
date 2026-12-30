# Running the Bedboard gateway

This is an operator guide for the alpha branch. The repository provides no public endpoint, Minecraft account, Hypixel key or API approval. The default Windows package works without this stack.

## Components

| Service | Responsibility |
| --- | --- |
| Caddy | HTTPS, request size and timeout limits, and the client address supplied to the gateway |
| Rust gateway | Validates requests, verifies Minecraft sessions, enforces permissions and returns Bed Wars statistics |
| PostgreSQL 17 | Stores accounts, hashed session grants and optional account copies |
| Redis 7.4 | Stores short-lived challenges, the shared profile cache, request counters and per-profile locks |

Only Caddy publishes ports. Keep the other three services on the same private deployment host. The database and Redis connections on the internal network do not use TLS. An external database or Redis service needs a protected transport and corresponding client configuration.

## Private validation

Use a dedicated Docker host with the Compose plugin, Python 3.11 or later and a Rust toolchain. Run these commands from the repository root.

```sh
python -B Infrastructure/Test.py
docker build -t bedboard-gateway:local -f Infrastructure/Dockerfile .
python -B Infrastructure/Smoke.py
```

The first script runs the backend contract suite against disposable PostgreSQL and Redis containers with fictional upstream responses. The smoke test uses a private certificate issuer and random loopback ports. It verifies the HTTPS boundary and sign-in challenge with statistics disabled, then checks the optional secret mount using a disposable, nonfunctional value. It makes no profile request. Both scripts clean up their own temporary resources.

## Deployment

1. Choose a DNS hostname you control and direct it to a dedicated Linux host. Use the exact lowercase hostname for the service and both client builds. The example name below is deliberately unresolvable.
2. Allow inbound TCP 80 and 443 for Caddy. Leave the gateway and storage ports private. The example network uses `172.29.158.0/28`. Change the subnet, proxy address, gateway address and `BEDBOARD_PROXY_IP` together if that range is in use.
3. From the repository root, create the service files once, as the deployment owner. Retain the private `Infrastructure/.runtime` directory across upgrades. Back it up securely with the database. Regenerating the files does not change passwords inside an existing database.
4. Review the calculated configuration, then start the stack with statistics off.

```sh
export BEDBOARD_HOST=stats.example.invalid
python -B Infrastructure/Configure.py
docker compose -f Infrastructure/compose.yaml config --quiet
docker compose -f Infrastructure/compose.yaml up -d --build --wait
```

Check `https://<your-host>/v1/config`. A new deployment should return `StatsEnabled` and `LibraryEnabled` set to false. The gateway applies its [schema](../Backend/migrations) with a database role restricted to the Bedboard schema. A startup failure leaves the desktop’s local match board available.

The supplied Caddy configuration expects to receive client connections directly. It overwrites `X-Real-IP`. The gateway accepts that field only from its configured proxy address. If adding a CDN, configure trusted proxy ranges and the real client address at the edge before relying on per-IP limits. Disable caching and request logging for `/v1/*` at every layer.

## Enabling statistics

Read the [Hypixel API policy](https://developer.hypixel.net/policies/) and [API reference](https://api.hypixel.net/) first. Register the project for its intended use. Use only the approved quota for this application. Do not distribute the key or ask players to enter their own.

Have the deployment secret manager mount the registered key at `Infrastructure/.runtime/HypixelKey`. Use a private parent directory and allow the gateway container user to read that file. Set `BEDBOARD_BUDGET` in the deployment environment to a positive number of requests per five minutes, leaving headroom under the assigned limit.

```sh
docker compose -f Infrastructure/compose.yaml -f Infrastructure/stats.yaml config --quiet
docker compose -f Infrastructure/compose.yaml -f Infrastructure/stats.yaml up -d --wait
```

The service refuses to start if a key and positive budget are supplied separately. To disable upstream access, recreate the gateway with the base configuration alone. To rotate a key, replace the secret and recreate the gateway. Do not paste credentials or API data into bug reports.

## Optional features

- Set `BEDBOARD_LIBRARY=1` in the Compose environment to offer manual account copies. A player must confirm every upload, merge or deletion. Keep the feature off until users understand who operates the service, what it stores and how to request deletion. The database stores one readable copy per account. Encrypt host storage and backups. A new upload replaces the copy. The service expires it after 30 days.
- The gateway also supports `BEDBOARD_SIGNALS=1` for private integrations. The supplied clients never post match or presence signals. Each accepted signal expires after 75 seconds. No player lists, detailed combat events or server addresses are accepted.
- The Windows client pair is built separately with `python -B Build.py --service-host <your-host>`. See the [client build guide](../docs/BUILDING.md). Rebuild both clients to change the service origin.

## Operations

The gateway logs aggregate status counts, startup errors and refresh reuse events. It omits URLs, credentials, player identifiers and response bodies. Use `docker compose -f Infrastructure/compose.yaml logs gateway` for these summaries. Keep upstream debug logs off.

The request ceilings are service defaults. Each rolling minute allows 6,000 gateway requests, 180 requests per IP, 30 authentication calls per IP and 20 profile lookups per account. Each paired session allows six renewals per minute. Account copies have a separate limit of ten operations per account per minute. The five-minute upstream window is shared across users and checked only on a cache miss. A 429 or exhausted upstream allowance adds a shared cooldown.

To revoke a specific account, use a parameterized database operation to set `accounts.blocked` and delete the account’s row in `sessions` in one transaction. The foreign key removes grants. Keep administrative access outside the HTTP service. Clearing a block requires an explicit operator action and a new sign-in.

Use `docker compose -f Infrastructure/compose.yaml down` to stop the deployment while preserving named volumes. Include the stats override on commands for a stats-enabled deployment. Review configuration, take a database backup and validate the new image against disposable stores before upgrading.
