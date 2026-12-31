# Linux source compatibility

Use the folder for the installation whose desktop handler is registered. The native launcher checks conventional XDG locations and the corresponding Flatpak app data locations. Explicit roots take precedence. Each root belongs to a stable profile. Moving the folder preserves identity when the same profile is edited.

| Source | Folder contents | Identity within profile | Handoff |
| --- | --- | --- | --- |
| Steam | `steamapps/appmanifest_*.acf` and optional `steamapps/libraryfolders.vdf` | Numeric App ID in the manifest, checked against its filename | `steam://rungameid/<id>` |
| Heroic | Heroic configuration folder with Epic, GOG, Amazon or sideload installation records | Runner and app ID | `heroic://launch/<runner>/<id>` |
| Lutris | Data folder containing `pga.db` | Installed record's numeric `games.id` | `lutris:rungameid/<id>` |
| itch.io | Configuration folder containing `db/butler.db` | Local cave ID | `itch://install?game_id=<game>&upload_id=<upload>&launch` |
| RetroArch | Configuration folder with JSON `.lpl` playlists | Original GTK key for the playlist content path | Native or Flatpak RetroArch with the selected core and content |
| Desktop | GTK entry for an installed game in an applications directory | Desktop file basename | `gio launch` with the checked desktop file |
| Flatpak | GTK entry matching a local deployment | Application ID | `flatpak run` with the verified ID |
| Manual | Absolute executable path, argument list and optional working directory | Local UUID | Direct process with individual arguments |

## Discovery

The desktop shows the saved library immediately. It scans enabled stores in the background on startup and when the window regains focus. Linux inotify watches installation indexes, including Steam library directories and SQLite WAL files. Bursts of changes trigger a scan of the affected profiles. When watches are unavailable, returning to the app or using Scan Again still refreshes the data. RetroArch additions require manual review.

Manage Sources keeps a draft until Done or a confirmed review. A failed read keeps the previous games. A partial read updates the records it can verify and leaves everything else in place. Choose Folder or Retry checks the affected profile. A permission denial suspends automatic reads for that profile. Restore access and choose the folder again. Disabling a profile preserves its games, artwork overrides and playlists.

Steam uses the installed bit in [AppState](https://docs.rs/reborn-formats/latest/reborn_formats/app_manifest/struct.AppManifest.html), checks the install directory when specified and looks for cached portraits, including [content-hash subdirectories](https://github.com/Nonary/Vibepollo/issues/554). When present, `appcache/appinfo.vdf` or its shards under `appcache/appinfo/` supply optional developer and tool metadata. A missing or malformed cache leaves valid installed manifests usable and preserves a previously known developer. Manifests alone cannot distinguish every tool from a game. Turn off automatic additions and use Review Games for manual selection.

For [Heroic](https://github.com/Heroic-Games-Launcher/HeroicGamesLauncher/wiki/Troubleshooting), the supported indexes relative to the chosen root are `legendaryConfig/legendary/installed.json`, `gog_store/installed.json`, `nile_config/nile/installed.json` and `sideload_apps/library.json`. Optional store caches supply titles, developers and local artwork. The [installation index determines membership](https://github.com/Heroic-Games-Launcher/HeroicGamesLauncher/issues/2691). The [runner-specific protocol](https://github.com/Heroic-Games-Launcher/HeroicGamesLauncher/issues/3836) leaves prefixes and runner settings to Heroic. Standalone Legendary discovery is outside this build.

Lutris selects by [record ID](https://github.com/lutris/lutris/issues/5276) because slugs can repeat. Optional [playtime in hours](https://github.com/lutris/lutris/blob/master/lutris/util/strings.py) is converted to seconds. Both Lutris and itch.io use read-only SQLite connections. For write-ahead logging, a private temporary copy includes the database and its WAL file so SQLite can create shared-memory files without modifying the source directory. The copy is removed when the connection closes. Discovery skips remote artwork and never queries credentials or runs commands.

The [itch.io protocol](https://itch.io/docs/itch/integrating/protocol-urls.html) addresses games and uploads. The launcher keeps the [cave ID](https://pkg.go.dev/github.com/itchio/butler/database/models#Cave) as its local key, rejects ambiguous matches and rechecks the installation immediately before opening the URI. An absent upload ID is accepted only for a unique installation. The app asks for confirmation. A different registered profile or a removal during the handoff can still cause the itch app to offer installation. Cancel that dialog and rescan. Cartridges never accepts an installation.

## RetroArch

Choose the native `~/.config/retroarch` folder or the Flatpak `~/.var/app/org.libretro.RetroArch/config/retroarch` folder. If both exist, use **Import Games** to choose the intended installation. The scanner reads only the core, playlist and thumbnail directory settings in `retroarch.cfg`. It defaults to `cores/`, `playlists/` and `thumbnails/` under the selected profile.

Save playlists in JSON format and set a core per game or a default core per playlist. The playlist filename supplies the system filter. The content path supplies the stable game identity, so changing a display label preserves history. Duplicate paths within a profile are flagged for review. Local PNGs in the system's `Named_Boxarts/` folder can supply missing covers. ROMs and cores stay in place.

Play rechecks the exact playlist entry, the local content and the chosen `*_libretro.so` file in the profile's cores directory or a supported system Libretro directory. Use trusted cores. RetroArch loads executable code from them. A missing or changed target requires a rescan. For RPCS3 launcher entries with a missing `PS3_GAME/USRDIR/EBOOT.BIN`, the scanner accepts a single unambiguous match one folder deeper under the same game. It leaves the original playlist unchanged.

Cartridges passes the core and game as separate arguments. Flatpak RetroArch needs permission to access both. For a directly observed native RetroArch process the recorded duration tracks the emulator process. Launcher cores, Flatpak and desktop shortcuts report handoff only. Desktop and Flatpak games are reconnected from recognized GTK records during migration. Discovery does not automatically import every application on the machine.

## Verification and limits

- Run `cargo test --locked --test retroarch --test local_library` for emulator discovery, migration and repeated first-run checks in disposable home directories.
- Run `cargo test --no-default-features --test providers` to exercise repeat discovery, relocated roots, invalid records and inaccessible sources using temporary fixtures.
- Run `cargo test --no-default-features --lib launch::tests` for local process execution, command validation, stale callbacks, failed requests, timeout and simulated provider handoffs. Only directly observed process lifetimes are timed. A wrapper that exits early ends the measured interval.
- Run `cargo test --no-default-features --lib native_xdg_handoff -- --ignored` on Linux with `xdg-open`, GIO and `update-desktop-database`. This passed for all four schemes with disposable XDG handlers. The test isolates desktop configuration and disables the session bus. It verifies URI delivery, without exercising the store clients themselves.
- Before qualifying a client package, repeat scans and a real launch with a test account, move its metadata root, rescan under the same profile and verify the intended copy starts. Repeat with access revoked. Record client version, desktop handler and observed result. Real client and Flatpak portal tests remain outstanding. The Flatpak environment rejects direct host executables.
- A successful handoff only records dispatch. The client can still require sign-in or decline to launch. After a timeout, check the client before retrying. The game can still be running. Provider-specific playtime shown after a rescan comes from local source metadata.
