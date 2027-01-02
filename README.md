<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="assets/icons/brand.png">
    <img src="docs/images/cartridges-spin.gif" width="144" height="144" alt="">
  </picture>
</p>
<h1 align="center">Cartridges</h1>
<p align="center"><strong>All your games. One library.</strong></p>
<p align="center">
  <a href="#installation">Install</a> ·
  <a href="docs/guide.md">User guide</a> ·
  <a href="#moving-from-gtk">Import a GTK library</a> ·
  <a href="#contributing">Contribute</a>
</p>

![Cartridges showing Hades selected in the library, with playlists on the left and Game Details expanded below the covers](docs/images/library.png)

Cartridges is a native Linux game launcher built with Rust and GPUI. Browse games from different stores, organize them into playlists and launch them with a keyboard, mouse or controller.

This project is an independent rewrite of [kramo’s original GTK launcher](https://github.com/kra-mo/cartridges). You can run both side by side.

**Your library stays on your computer.** Browse, search and edit offline without a Cartridges account. A store may still ask you to sign in to play.

## Supported sources

<p align="center">
  <img src="assets/icons/steam.svg" width="24" height="24" align="middle" alt="">&nbsp;<strong>Steam</strong> &emsp;
  <img src="assets/icons/heroic.svg" width="24" height="24" align="middle" alt="">&nbsp;<strong>Heroic</strong> &emsp;
  <img src="assets/icons/lutris.svg" width="24" height="24" align="middle" alt="">&nbsp;<strong>Lutris</strong> &emsp;
  <img src="assets/icons/itch.svg" width="24" height="24" align="middle" alt="">&nbsp;<strong>itch.io</strong> &emsp;
  <img src="assets/icons/retroarch.svg" width="24" height="24" align="middle" alt="">&nbsp;<strong>RetroArch</strong>
</p>

Cartridges automatically finds games installed through Steam, Heroic, Lutris and itch.io. Open **Manage Sources** to choose folders or review new games before adding them. You can also [import RetroArch playlists](docs/sources.md#retroarch) or add a local executable with <kbd>Ctrl</kbd> + <kbd>N</kbd>.

## Inside the library

Click the handle at the top of the Gallery’s bottom bar to show or hide **Game Details**. Drag it up or down to resize the bar. For a wider grid, press <kbd>Ctrl</kbd> + <kbd>B</kbd> to collapse the sidebar.

![Twelve game covers in two rows with the sidebar collapsed and Game Details hidden](docs/images/cover-grid.png)

**List view** shows where each game came from and when you last played it. If you own two copies, each keeps its own cover, launch command and history. **Playlists** let you mix games from different sources and drag them into the order you want to play them.

<p align="center">
  <a href="docs/images/desktop-list.png"><img src="docs/images/desktop-list.png" width="49%" alt="Desktop List view with sources, last played times and Hades details"></a>
  <a href="docs/images/playlist.png"><img src="docs/images/playlist.png" width="49%" alt="Up Next playlist with Hollow Knight moved to the first position"></a>
</p>

## Installation

This early Linux build runs from source. [Clone the repository](docs/installation.md#run-from-a-checkout) and run commands from its root. If you use the GTK app, you can [preview the import](docs/migration.md#first-import-from-the-terminal) before your first launch.

<details>
<summary>Build and desktop requirements</summary>

- Rust 1.92 or newer, a C toolchain, pkg-config and development libraries for SQLite, GLib/GIO, XCB, libxkbcommon and libxkbcommon-x11.
- Wayland or X11, a GPUI-compatible graphics driver, a file chooser portal and xdg-utils.
- GNU Make, Python 3 and GIO for desktop installation. Install SDL3 for gamepads.

</details>

| Action | Command |
| --- | --- |
| Count detected games without changing your library | `./scripts/run.sh --scan` |
| Build and open Cartridges | `./scripts/run.sh` |
| Install and open **Cartridges (Native)** for your account | `make refresh-gui` |

Both launchers use the checkout’s **`.library/`** directory. Keep it when updating. See [installation and storage](docs/installation.md) for updates, removal and standalone builds.

## Keyboard and controller

Press <kbd>Ctrl</kbd> + <kbd>K</kbd> to search or <kbd>Enter</kbd> to play. With a gamepad, use the left stick or D-pad to browse, the right stick to scroll, **LT** to search and **A** to play. Button hints follow the device you use.

<p align="center">
  <a href="docs/images/list.png"><img src="docs/images/list.png" width="32%" alt="Compact list with Firewatch selected"></a>
  <a href="docs/images/details.png"><img src="docs/images/details.png" width="32%" alt="Game Details for Hades in a narrow window"></a>
  <a href="docs/images/search.png"><img src="docs/images/search.png" width="32%" alt="On-screen keyboard for controller search"></a>
</p>

[Keyboard shortcuts](docs/guide.md#keyboard) · [Gamepads, Steam Input and touchpads](docs/guide.md#steam-controller-and-gamepads)

## Moving from GTK

Open **Settings → Copy an older library** to preview and copy your games. The original library stays intact. See the [migration guide](docs/migration.md) for first-run imports, command review and recovery.

## Contributing

[Report a bug](https://github.com/jacksonsalopek/cartridges/issues/new?title=Bug%20report%20%E2%80%94%20) · [Request a feature](https://github.com/jacksonsalopek/cartridges/issues/new?title=Feature%20request%20%E2%80%94%20) · [Contribution guide](CONTRIBUTING.md)

## Credits and license

- [@sethcottle](https://github.com/sethcottle) created the app icon, sidebar mark and animated cartridge.
- [kramo and contributors](https://github.com/kra-mo/cartridges) created the original Cartridges.
- [Zed Industries](https://github.com/zed-industries/zed) built GPUI. The [design frames](docs/spec.md#library-and-navigation) supplied the interface references and control icons.

This rewrite has no project-wide license yet. Third-party notices cover the [adapted GPUI input](licenses/GPUI-APACHE.txt) and [Noto Sans](licenses/NotoSans-OFL.txt).
