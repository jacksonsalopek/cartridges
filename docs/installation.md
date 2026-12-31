# Installing Cartridges on Linux

[Requirements](../README.md#installation) · [Desktop installation](#desktop-installation) · [Library locations](#library-locations) · [Native archive](#native-archive)

## Run from a checkout

Install the [build and desktop requirements](../README.md#installation), then get the source.

```sh
git clone https://github.com/jacksonsalopek/cartridges.git
cd cartridges
./scripts/run.sh --scan
```

The script builds the release binary when needed. The read-only scan reports game counts for each source and checks for an older GTK library. To bring an older collection into an empty library from the terminal, follow [first import](migration.md#first-import-from-the-terminal) before opening Cartridges.

Run `./scripts/run.sh` to open the library. By default, Cartridges adds games from enabled stores as it discovers them. Use **Manage Sources** to change folders or switch to manual review. Each store client needs to handle its own launch links. See [source compatibility](sources.md) for client setup and [the user guide](guide.md) for adding games.

## Desktop installation

Close any window using the same library. Run the following from the checkout in a desktop terminal.

```sh
make refresh-gui
```

This installs **Cartridges (Native)** for your account and checks that the new process opened the library. Start it again from the app launcher or run `~/.local/bin/cartridges-native`. The GTK app stays available under its original name.

- **Install without opening** with `make install-user`. The executable and launcher go under `~/.local`. The desktop entry and icons go under `$XDG_DATA_HOME`, which defaults to `~/.local/share`.
- **Update** the checkout, then repeat `make refresh-gui`. Keep the checkout in place because the installed launcher points to its library. If you move the checkout, move `.library/` with it and rerun the installer.
- **Uninstall** with `make uninstall-user`. This removes the native app, launcher, desktop entry and icons. The library stays in the checkout.

## Library locations

The launch command determines which library opens. If your games seem to be missing after switching builds, check the location before importing them again.

| Launch method | Library |
| --- | --- |
| `./scripts/run.sh` or **Cartridges (Native)** | The checkout’s Git-ignored `.library/` directory |
| `cargo run --locked` or the binary from the native archive | The XDG directories below |
| Standalone binary with `--library-dir DIR` | The chosen directory, using the same layout as `.library/` |

The current application ID is `io.github.jsalopek.Cartridges`. XDG paths use a subdirectory with this name under each root.

| Contents | Checkout | XDG root and default |
| --- | --- | --- |
| SQLite database, backups and covers | `.library/data/` | `$XDG_DATA_HOME` or `~/.local/share` |
| View preferences | `.library/config/view.json` | `$XDG_CONFIG_HOME` or `~/.config` |
| Disposable thumbnails | `.library/cache/` | `$XDG_CACHE_HOME` or `~/.cache` |

To open an existing library with `--library-dir`, choose the folder containing `data/library.sqlite3`. Close Cartridges before backing up or restoring the entire data directory. See [recovery](migration.md#recovery) for schema upgrades and backup instructions.

## Native archive

Build and try an unpacked archive from the checkout using the system libraries on your machine.

```sh
./scripts/package-native.sh
tar -xzf "target/cartridges-linux-$(uname -m).tar.gz"
"cartridges-linux-$(uname -m)/bin/cartridges"
```

The archive includes the binary, a desktop entry, icons, documentation and notices. Extraction leaves the desktop unchanged. The desktop entry expects `cartridges` on `PATH`. To remove this build, remove the extracted directory. Your XDG library stays in place.
