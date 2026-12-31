# Bringing a GTK Cartridges library forward

Open **Settings → Copy an older library** and select the old folder that contains `games/` and, optionally, `covers/`. The usual native path is `${XDG_DATA_HOME:-$HOME/.local/share}/cartridges`. The Flatpak path is typically `~/.var/app/page.kramo.Cartridges/data/cartridges`.

The checkout script and desktop installer use `.library/` in the checkout. Running the binary directly uses `${XDG_DATA_HOME:-$HOME/.local/share}/io.github.jsalopek.Cartridges` by default. Keep the old and new directories separate. See [library locations](installation.md#library-locations) before restoring a backup.

Preview reads local files only. Review the counts and issues before copying. A game that needs command review is ready to **copy**, but Play stays disabled until you choose an executable and arguments in Edit Game. Unrecognized sources are copied disabled. Removed records stay in the original folder. Blacklisted entries are hidden and disabled. Conflicts and malformed records stay in the original folder and are identified in the report. If the format is unknown, migration stops.

## First import from the terminal

For an empty library, run `./scripts/run.sh --scan` before opening the launcher. This read-only preview counts the games available from each source and the GTK records ready to copy. If it finds several GTK libraries, append `--legacy-dir DIR` to both commands to choose one.

After reviewing the preview, run `./scripts/run.sh --import-local` to copy the detected GTK library and add available games from unambiguous sources. Once the new library contains games, this command leaves it unchanged. Use Settings to copy an older library later or **Import Games** to review changes to installed games.

## What the reader accepts

The [v2.12.1 release](https://github.com/kra-mo/cartridges/releases/tag/v2.12.1) writes individual JSON records. The [runtime schema constant](https://github.com/kra-mo/cartridges/blob/v2.12.1/cartridges/shared.py.in) is **1.5** even though the [format document](https://github.com/kra-mo/cartridges/blob/v2.12.1/docs/game_id.json.md) says 2.0. This build accepts the writer's 1.5 format. It cannot determine the exact GTK application release from the records alone.

- `tests/fixtures/legacy/v2.12.1/games` contains six synthetic games serialized by the installed 2.13.1 Flatpak writer. Its `FileManager.main` Python syntax tree was compared with the [tagged 2.12.1 writer](https://github.com/kra-mo/cartridges/blob/v2.12.1/cartridges/store/managers/file_manager.py) and matched. The fixture includes a small generated WebP-compressed TIFF. No personal game records were used.
- The reader maps Steam, Heroic and Lutris IDs only when the entire command matches the [released importers](https://github.com/kra-mo/cartridges/tree/v2.12.1/cartridges/importer) and passes provider validation. It retains the itch cave ID and game ID. Because the old format lacks an upload ID, enable the migrated itch.io profile and rescan it before launch. The reader recognizes native and Flatpak RetroArch commands with the original content key. It requires a fresh playlist scan before Play. Desktop and Flatpak commands must match installed application records. All manual, edited and unknown commands remain inert for review. No command runs during migration.
- A positive last-played value is the legacy launch timestamp. The writer did not store durations, favorites or a GPU preference. The reader also accepts optional `favorite` and `dedicated_gpu` booleans. No playtime is inferred.
- The dataset key is derived from the canonical folder path. Repeating a copy from that folder skips previously mapped IDs and preserves edits. Moving or copying it to another path creates a separate dataset. The GTK format does not reliably identify the installation. Migrated store and emulator profiles start disconnected. The desktop opens Import Games after copying entries that require a fresh RetroArch or itch.io scan. Confirm the correct folders and apply the scan, even if it shows zero new titles. The explicit `--import-local` first-run command performs this step for unambiguous installations and excludes removed GTK IDs from the initial additions. The copied title, developer and unreviewed command survive a rescan. A changed record key that collides with an existing source ID is reported as a conflict. Matching titles never merge.
- Preview handles up to 100,000 directory entries, 64 KiB per record and 128 MiB of metadata. Symlinks and non-regular children are rejected. Artwork follows the [released lookup order](https://github.com/kra-mo/cartridges/blob/v2.12.1/cartridges/game.py) of GIF, then TIFF. Only the first frame is retained. The TIFF reader handles WebP strips that omit transparency for fully opaque pixels. Images must be at most 24 MiB and 4096 pixels per side and fit decoder limits. Invalid artwork is reported and skipped. Managed PNGs fit within 1800 × 2700. Disposable thumbnails fit within 300 × 450 and are periodically pruned to 2,048 files or 256 MiB.

## Recovery

The first writable open of a version 1 native database creates and verifies a private SQLite copy at `backups/before-discovery-<uuid>.sqlite3` beside the database. The upgrade adds automatic discovery preferences and saved exclusions in one transaction. Earlier builds cannot open version 2. To return to an older build, restore the version 1 backup using the steps below. Opening it with the new build will upgrade it again. The read-only `--scan` command leaves the schema unchanged.

Activation rechecks the reviewed files and stages copies of the artwork and database. The dry run checks database integrity, foreign keys, counts, mappings and record contents. A single transaction then applies the same records to the active database at the verified revision. A concurrent edit invalidates that revision. Cancellation up to the final commit check or a failed copy leaves active records unchanged. A hard interruption can leave unreferenced staging files. Retrying is safe. The data directory must support local hard links within one filesystem, and the reader needs Linux `/proc/self/fd`.

Each successful copy that adds games keeps a private pre-migration database under `backups/before-migration-<uuid>.sqlite3` in the new data directory. A backup points to the existing cover files. Preserve the whole data directory when making an external backup.

1. Close all windows and processes using the library. Save a copy of the entire new data directory.
2. Check the chosen backup with `sqlite3 -readonly "$backup" 'PRAGMA integrity_check; PRAGMA foreign_key_check;'`. Expect a single `ok` and no foreign-key rows.
3. Move the current `library.sqlite3` and any matching `-wal`, `-shm` and `-journal` files together into a separate recovery folder. Copy the selected backup into the original data directory as `library.sqlite3`. Keep `covers/` in place.
4. Reopen the matching build and check the library. To reverse the restore, close the app and put the saved directory back.

Run `cargo test --no-default-features --test recovery` to exercise cancellation, failed staging, retry, rollback, a restored database and artwork limits. The library tests also exercise read-only inspection, the version 1 backup, lock contention during upgrade and persistence after reopening.
