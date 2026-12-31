<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="assets/icons/brand.png">
    <img src="docs/images/cartridges-spin.gif" width="144" height="144" alt="">
  </picture>
</p>
<h1 align="center">Cartridges</h1>
<p align="center">A game launcher for Linux that brings your stores, emulators and local games into one library.</p>
<p align="center">
  <a href="#run">Run from source</a> ·
  <a href="#install-for-your-desktop">Install</a> ·
  <a href="docs/guide.md">User guide</a> ·
  <a href="docs/migration.md">Bring a GTK library forward</a>
</p>

![The Cartridges library with Hades selected, playlists and stores on the left, and launch settings on the right](docs/images/library.png)

Cartridges finds games you’ve installed through **Steam, Heroic, Lutris and itch.io**. Add a local executable or bring in a **RetroArch** playlist, then pick a game by its cover and press <kbd>Enter</kbd> to play.

The launcher is written in Rust with GPUI. Your library lives on your computer, so you can browse, search and edit it offline. A store may still ask you to sign in when you launch a game.

> **Cartridges 0.1.0 is an early build.** [Try the demo](#try-the-demo) to explore a sample library. It simulates launches and discards changes when you quit.

## What it does

**Find the right copy.** Search by title or developer, or sort by last played, date added or title. If you own a game in two stores, each copy keeps its own cover, launch command, history and playlists.

**Plan what to play next.** Put a Steam game and a RetroArch favorite in the same playlist. Drag them into order, or use <kbd>Alt</kbd> + <kbd>↑</kbd> and <kbd>Alt</kbd> + <kbd>↓</kbd>. If you hide a game, it returns to its place when you restore it.

**Make room for covers.** Collapse the sidebar with <kbd>Ctrl</kbd> + <kbd>B</kbd>. Drag the edge of Game Details to resize it or tuck it away. Switch to List and the same game stays selected.

**Pick up a controller.** Move with either stick or the D-pad. The button hints follow the last device you used. In a small window, you can browse the list, open Game Details and search with the on-screen keyboard.

<p align="center">
  <img src="docs/images/list.png" width="32%" alt="Compact list with Firewatch selected and controller buttons along the bottom">
  <img src="docs/images/details.png" width="32%" alt="Game Details for Hades in a narrow window">
  <img src="docs/images/search.png" width="32%" alt="On-screen keyboard for searching with a controller">
</p>

## Controls

| Action | Keyboard | Gamepad |
| --- | --- | --- |
| Select a game | Arrow keys | D-pad or either stick |
| Play | <kbd>Enter</kbd> | A |
| Search | <kbd>Ctrl</kbd> + <kbd>K</kbd> | LT |
| Open Game Details | <kbd>Ctrl</kbd> + <kbd>D</kbd> | X |
| Add to a playlist | <kbd>Ctrl</kbd> + <kbd>P</kbd> | Y |
| Go back | <kbd>Esc</kbd> | B |
| Show shortcuts | <kbd>F1</kbd> | View |

Install the SDL3 runtime (`libSDL3.so.0`) for gamepad support. The table uses Xbox labels. See the [keyboard shortcuts](docs/guide.md#keyboard) and [Steam Input and touchpad guide](docs/guide.md#steam-controller-and-gamepads) for more controls.

## Run

You’ll need Linux, Rust 1.92 or newer, a C toolchain, pkg-config and development libraries for SQLite, GLib/GIO, XCB, libxkbcommon and libxkbcommon-x11. Use a Wayland or X11 session with a GPUI-compatible graphics driver, a file chooser portal and xdg-utils. Each store client needs to handle its own launch links.

From the repository root, preview what Cartridges can find.

```sh
./scripts/run.sh --scan
```

The scan is read-only. To copy a GTK Cartridges library and add detected installations to an empty library, run `./scripts/run.sh --import-local` **before opening the app**. If the scan finds several GTK libraries, add `--legacy-dir DIR` to choose one. You can also [preview and copy a library from Settings](docs/migration.md) later.

Start the launcher from the same directory.

```sh
./scripts/run.sh
```

The script builds the release binary as needed. Keep the checkout’s **`.library/`** directory when updating. It holds your database, covers, preferences and thumbnails.

### Adding games

- **Store games** appear automatically by default. Open **Manage Sources** to choose folders or turn off automatic additions. Press <kbd>Ctrl</kbd> + <kbd>I</kbd> to review changes.
- **RetroArch** games need a playlist and a core. [Set up RetroArch](docs/sources.md#retroarch), review the import, then pick a system in the sidebar.
- **Local games** can be added with <kbd>Ctrl</kbd> + <kbd>N</kbd>. Choose an executable and review its arguments before saving.

If a drive goes missing, Cartridges keeps the games and offers **Reconnect**. Reattach the drive and choose **Retry** on the affected folder. The [source guide](docs/sources.md) covers each client and how to reconnect desktop and Flatpak entries from a GTK library.

### Try the demo

```sh
cargo build --locked
./scripts/demo.sh
```

The demo starts with 12 visible games and two hidden games. Open **Import Games** to preview six more. The screenshots use local artwork from `.fixtures/`. A fresh checkout shows title placeholders. The optional `./scripts/demo.sh --friends` uses simulated activity available only in the demo.

## Install for your desktop

Close any older build using this library. With GNU Make, Python 3 and GIO installed, run the following from the checkout.

```sh
make refresh-gui
```

This installs and opens **Cartridges (Native)** for your account. Launch it again from your desktop or with `~/.local/bin/cartridges-native`. It uses the same `.library/` as `./scripts/run.sh`, so keep the checkout in place. The GTK app remains available under its original name.

| Command | Result |
| --- | --- |
| `make install-user` | Install under `~/.local` and put the desktop entry and icons in the XDG data directory. |
| `make uninstall-user` | Remove the native app and keep the library. |
| `make deploy-local` | Install under `target/local` only. Run `./target/local/bin/cartridges-native` to start. |
| `make test-deploy` | Test installation, upgrades and removal in a temporary home. Requires desktop-file-utils. |

## Storage and packaging

Running `cargo run --locked` or the packaged binary directly uses a separate XDG library. Under the provisional ID `io.github.jsalopek.Cartridges`, the data directory holds the database, backups and covers, the config directory holds `view.json`, and the cache holds thumbnails. The default roots are `~/.local/share`, `~/.config` and `~/.cache`, respectively.

Pass `--library-dir DIR` to use a directory containing `data/library.sqlite3`. Close the app before backing up or restoring it. The first writable open of a version 1 library saves a [backup](docs/migration.md#recovery) before upgrading to version 2.

To build and run an unpacked native archive without registering a desktop entry, use these commands.

```sh
./scripts/package-native.sh
tar -xzf "target/cartridges-linux-$(uname -m).tar.gz"
"cartridges-linux-$(uname -m)/bin/cartridges"
```

The archive includes the binary, desktop entry, icons, documentation and notices. The desktop entry expects `cartridges` on `PATH`. Removing the extracted directory leaves the XDG library intact.

See [verification and release gaps](docs/verification.md) for tests and benchmarks, and [sharing GPUI components with Tributary](docs/verification.md#sharing-gpui-components-with-tributary) for development across both projects.

## Credits

- [@sethcottle](https://github.com/sethcottle) created the Cartridges icon kit, including the desktop icon, sidebar mark and animated cartridge.
- The [design frames](docs/spec.md#library-and-navigation) supplied the interface references and control icons.
- Cartridges bundles Noto Sans Regular and Medium. Install the full Noto Sans family for heavier weights. Notices for the fonts and adapted GPUI input are in `licenses/`.
