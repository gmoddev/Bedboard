# Bedboard protocol

The [Windows dashboard](../Desktop) and [Forge link](../Link) always use a local TCP connection for game data. A hosted build pairs the two with the [gateway](../Backend) only after a player asks to sign in. The game keeps running if the gateway is unavailable.

## Pairing

```mermaid
sequenceDiagram
    actor Player
    participant Desktop
    participant Link
    participant Gateway
    participant Mojang
    Player->>Desktop: Pair with Link
    Desktop->>Link: Desktop proof digest over loopback
    Player->>Link: Confirm pairing in game
    Link->>Gateway: Challenge for profile and digest
    Gateway-->>Link: Single-use challenge
    Link->>Mojang: Authlib joinServer with locally derived ID
    Link->>Gateway: Challenge and fresh Link nonce
    Gateway->>Mojang: hasJoined for name and derived ID
    Mojang-->>Gateway: Verified name and UUID
    Gateway-->>Link: Link credentials and bound ticket
    Link->>Desktop: Ticket, UUID and proof digest over loopback
    Desktop->>Gateway: Ticket and original desktop verifier
    Gateway-->>Desktop: Desktop credentials
```

The verified identity is the UUID returned by the session service. It must match the claimed UUID and profile name. This check establishes control of a Minecraft session. It cannot attest that a particular client binary is running or that the account is on Hypixel.

Link calls the game’s existing Authlib session service on a worker thread. The player does not enter a Microsoft password or copy a Minecraft token. Bedboard never receives the game credential through its network protocol.

### Challenge format

All random values in this flow contain 32 random bytes encoded as 64 lowercase hexadecimal characters. The desktop creates a fresh verifier for each attempt and sends only its SHA-256 digest, encoded in lowercase hex, to Link. The digest input is the ASCII verifier string.

Link creates its nonce **after** receiving the challenge. Both implementations use the following UTF-8 input, with one LF between fields and no final newline.

```text
Bedboard v1
<lowercase service hostname>
<32-character lowercase UUID without dashes>
<case-preserved Minecraft name>
<desktop digest>
<challenge>
<Link nonce>
```

The server ID is the character `7` and the first 39 lowercase hex characters of the SHA-256 digest. Both clients pin the service hostname at build time. The gateway can never specify an arbitrary server ID to Link. See [Link’s implementation](../Link/src/hosted/java/com/qck/bedboard/SignIn.java) and [gateway verification](../Backend/src/Auth.rs).

The gateway atomically consumes each challenge before contacting Mojang. It discards the returned properties. It binds the one-time ticket to the original desktop digest. Pairing fails if a ticket was consumed, expired or presented with the wrong verifier. The desktop checks the role and UUID before accepting a grant.

| Item | Lifetime | Storage |
| --- | --- | --- |
| Desktop pairing prompt | 120 seconds | Process memory |
| Challenge | 60 seconds | Redis |
| Pairing ticket | 120 seconds | Bound digest in PostgreSQL |
| Access credential | Up to 15 minutes | Client memory and server-side digest |
| Refresh credential | One use within 24 hours of sign-in | Client memory and server-side digest |
| Successful profile | Four hours from upstream fetch | Redis and desktop memory |
| Optional account copy | 30 days from last upload | PostgreSQL |

The client roles rotate independently. A refresh replaces the role’s access and refresh credentials in one transaction. Used refresh digests remain associated with the session until expiry. Reuse revokes both roles. Clients restart pairing after an ambiguous refresh failure. A new verified login replaces the account’s earlier pair. Either role may revoke the whole pair.

## HTTPS v1

The gateway takes JSON with case-sensitive field names. Authenticated calls use `Authorization: Bearer <credential>`. Send a refresh credential only to refresh or log out. All other authenticated calls require the current access credential. Credentials never appear in URLs. Requests have no query parameters. Send empty bodies for GET, DELETE, refresh and logout.

| Method and path | Caller | Input and effect |
| --- | --- | --- |
| `GET /v1/config` | Public | Capabilities and lifetimes |
| `POST /v1/auth/challenge` | Link | `Account`, `Name`, `Binding` |
| `POST /v1/auth/verify` | Link | `Challenge` and `Nonce`. Returns `Session`, `Ticket` and `ExpiresIn` |
| `POST /v1/auth/pair` | Desktop | `Ticket` and `Verifier`. Returns a desktop grant |
| `POST /v1/auth/refresh` | Either | Rotates the calling role’s grant |
| `POST /v1/auth/logout` | Either | Invalidates the pair and returns 204 |
| `GET /v1/session` | Either | Account, client role, scopes and remaining session time |
| `GET /v1/player/{uuid}` | Desktop | Requires the matching visible name in `X-Bedboard-Player` |
| `POST /v1/presence` | Link, optional | Boolean `Connected` |
| `POST /v1/match/events` | Link, optional | `Phase` equal to `Started` or `Ended` |
| `POST /v1/library` | Desktop, optional | Replaces the signed-in account’s copy after confirmation |
| `GET /v1/library` | Desktop, optional | Retrieves the signed-in account’s copy for a local merge |
| `DELETE /v1/library` | Desktop, optional | Removes the online copy and retains local files |

[Shared wire types](../Shared/src/Sessions.rs) define grants and projected player data. The grant includes `Account`, `Client`, `Access`, `Refresh`, `ExpiresIn`, `SessionRemaining`, `StatsEnabled` and `LibraryEnabled`. The gateway selects permissions from its stored role and deployment settings. A client cannot request more scopes.

Missing or expired credentials return 401. A missing permission returns 403. An unavailable profile or absent copy returns 404. On 429, respect `Retry-After` in seconds. An unavailable dependency returns 503. No error echoes submitted fields or upstream responses. Bodies are limited to 2 KiB, with a 64 KiB exception for the [account copy](../Shared/src/Library.rs).

### Local bridge

The desktop binds only IPv4 loopback and writes a random port and a fresh 128-bit pairing value to `Link.txt` under the current Windows profile. One peer may be connected. The initial line is `Bedboard/1 <value>` or `Bedboard/2 <value>` followed by LF. Version 1 handles local frames. Version 2 adds the control messages below. Both use a single byte `1` to acknowledge the handshake.

Normal input is one bounded JSON [frame](../Desktop/src/Protocol.rs) per line or `.` for a heartbeat. After each line a version 2 desktop replies with `1`, `X` to forget a pairing, or `P` followed by a 64-character desktop digest. Link replies with `!<digest> <uuid> <ticket>` or `!<digest> -` on failure. Neither role’s access or refresh credential crosses this channel.

The discovery file authenticates the local peer against unrelated connections. Programs running under the same Windows account can read it. Protect the user profile and install only trusted mods. The in-game approval and bound verifier add separate checks for online pairing.
