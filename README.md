# Bedboard 2.0 alpha

Bedboard is a Windows companion for Hypixel Bed Wars on Minecraft 1.8.9. It shows the match roster in a separate window, with player heads, team colors and final eliminations. Bedboard Link, a client-side Forge mod, sends the visible match information to the dashboard on the same PC.

**Current availability**

This branch includes the source for an optional stats service. No public service is running and no Hypixel API key is supplied. The default Windows package works locally. **Preview match** uses fictional lifetime stats. Only a separate developer build has a key field.

![Bedboard showing a sample Bed Wars roster](docs/images/match.png)

## Getting started

You can try the dashboard without launching Minecraft. Open `Bedboard.exe` and select **Preview match**. If a Windows package is unavailable, follow the [build instructions](docs/BUILDING.md).

For Lunar Client, use Windows x64 and the Minecraft 1.8.9 profile with custom Forge mods enabled.

1. Close Minecraft and Bedboard. Extract the Windows ZIP from [Releases](https://github.com/gmoddev/Bedboard/releases).
2. Open `%USERPROFILE%\.lunarclient\profiles\1.8\mods\forge-1.8.9` in File Explorer.
3. Move older Bedboard files out of that folder. Copy in `Bedboard.exe` and the Bedboard Link JAR from the same ZIP. The mod checks that the two files match before launching the dashboard.
4. Start Lunar Client and join Hypixel. Names appear once the match starts and the roster is visible.

Use English sidebar text and game messages for match detection. If the dashboard stays closed, start it manually and check **Settings → Match & tabs**.

## During a match

- **Match** shows the roster. Filter by name or team, right-click to copy a name, or select a player to open a tab. Players who receive a final death move to the bottom by default.
- **Me** shows your kills, finals, deaths and beds for the current game when the companion can read them.
- **Team** groups teammates and lets you copy one name or the whole team.
- **Saved** keeps player bookmarks and optional match summaries. Game history starts off and can retain up to 50 matches.

![The Me tab showing local counters for a sample match](docs/images/me.png)

Settings also control grid density, tab behavior, combat notifications and clipboard actions. Automatic copying is off by default. When enabled, it replaces the current clipboard contents.

| Shortcut | Action |
| --- | --- |
| Ctrl+F | Find a player |
| Ctrl+M / Ctrl+T | Open Me / Team |
| Ctrl+click | Save a player from the roster |
| Ctrl+C | Copy the selected name |
| Ctrl+Tab | Switch tabs |
| Ctrl+W / Ctrl+Shift+W | Close one tab / all player tabs |

## Paired builds

A paired build connects to one HTTPS service chosen by its operator. The Account page displays the hostname. Install a pair only from an operator you trust.

1. In Minecraft, open **Options → Controls → Bedboard** and assign a key to **Confirm Bedboard pairing**.
2. Join Hypixel and choose **Settings → Account → Pair with Link** in the dashboard.
3. Return to the game and press the assigned key once within two minutes.
4. Open a player profile, **Me** or a teammate’s stats to request a lookup. Use **Sign out** to disconnect both clients.

![Pairing prompt in a sample hosted build](docs/images/pairing.png)

The gateway verifies the Minecraft account and gives each client separate permissions. The desktop can request one public player profile at a time. Link keeps the live roster and combat events on this PC. A new verified sign-in replaces the previous pair. Sessions last at most 24 hours.

If the operator enables **Account backup**, you can manually save, merge or delete a copy. Backups include the public names and UUIDs you saved on this PC and your local game summaries. They exclude heads, the remembered Me profile and player rosters. Upload replaces the existing copy for 30 days. Merge fills free slots and respects the game cache limit. Nothing is uploaded automatically.

## Repository

| Directory | Contents |
| --- | --- |
| [Desktop](Desktop) | Native Windows dashboard and the NativeAppKit modules it uses |
| [Link](Link) | Client-side Forge 1.8.9 mod, build tooling and tests |
| [Backend](Backend) | Rust HTTP service, PostgreSQL migrations and Redis support |
| [Shared](Shared) | Bed Wars parser, identity checks and wire types |
| [Protocol](Protocol) | Pairing sequence, local transport and HTTPS routes |
| [Infrastructure](Infrastructure) | Docker image, Compose services and deployment checks |

Use the [build guide](docs/BUILDING.md) for the three client configurations. See the [operator guide](Infrastructure/README.md) to run a private gateway.

## Local data

Bedboard Link connects to the dashboard over the Windows loopback interface. Settings and local saved data are stored under `%LOCALAPPDATA%\qck\Bedboard\Data`. Match summaries contain your counters and aggregate team counts. Player bookmarks are stored separately. Keep this folder private when reporting a problem.

See [third-party notices](THIRD_PARTY_NOTICES.txt) for dependency licenses.

Bedboard is an independent project with no affiliation with Hypixel, Mojang, Microsoft or Lunar Client. Review [Hypixel’s modification rules](https://support.hypixel.net/hc/en-us/articles/6472550754962-Hypixel-Allowed-Modifications) and [API policy](https://developer.hypixel.net/policies/) before use. Server approval is not implied.
