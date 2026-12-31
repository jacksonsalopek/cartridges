# Cartridges for Linux

Cartridges is a local game launcher written in Rust and GPUI. It supports manual entries, Steam, Heroic, Lutris, itch.io and RetroArch. It can also reconnect existing GTK entries for installed desktop and Flatpak games. Each installation has its own identity, launch target, history, cover and playlist memberships. Browsing and editing work offline. The store clients may require sign-in to play.

## Run

On Linux, use Rust 1.92 or newer, a C toolchain and pkg-config. Install development libraries for SQLite, GLib/GIO, XCB, libxkbcommon and libxkbcommon-x11. The desktop needs a GPUI-compatible graphics driver, a Wayland or X11 session and a file chooser portal. Install xdg-utils and register the appropriate client for each URI scheme you plan to launch.

From a source checkout, open the local library with **`./scripts/run.sh`**. It builds the release binary when needed and keeps your database, managed covers, preferences and thumbnails together under the Git-ignored `.library/` directory. Keep this directory when updating. The script leaves the desktop configuration of other apps unchanged.

For a fresh checkout, preview the local sources first. Run the second command only if you want to copy the detected GTK library and add available installations from unambiguous sources.

```sh
./scripts/run.sh --scan
./scripts/run.sh --import-local
./scripts/run.sh
```

`--scan` is read-only. If multiple GTK libraries exist, add `--legacy-dir DIR` to choose one. Once the native library contains games, repeating `--import-local` leaves it unchanged. Use **Import Games** (Ctrl+I) to review later changes. Select **RetroArch** in the sidebar to browse individual systems. See [emulator setup](docs/sources.md#retroarch) for playlist and core requirements.

Running `cargo run --locked` or the packaged binary directly uses a separate XDG library by default. Use `--library-dir DIR` to open an existing directory that contains `data/library.sqlite3`. The first writable open of a version 1 library saves a [backup](docs/migration.md#recovery) before upgrading it to version 2.

**Manage Sources** opens from the plus beside Sources, the collapsed sidebar or Settings. Steam, Heroic, Lutris and itch.io games appear automatically by default. Cartridges reads local installation records when you open the app, return to it or change a watched installation index. Turn off **Add installed games automatically** to refresh known games while holding new ones for review. Choose a new folder on the existing row to move a library. **Done** saves the settings. **Cancel** discards the draft.

**Review Games** opens the import preview with the draft folders and settings. Ctrl+I opens the preview directly. Confirm the games you want to add. Skipped and undone games stay unchecked until you select them again. Undo is available for the latest manual batch until another batch commits or the launcher closes. If a drive disappears, Cartridges keeps your games and replaces Play with **Reconnect**. Reattach the drive and use **Retry** on the affected folder.

**Add Game** takes an absolute executable path with individually quoted arguments. Review the argument preview before saving. Commands run directly, without an implicit shell. In **Edit Game**, use the source value beside a changed field to restore just that field, then choose **Save Changes**. Clearing the developer field explicitly keeps it empty across refreshes.

In Settings, **Copy an older Cartridges library** previews the legacy folder before copying. See [migration and recovery](docs/migration.md) for format limits, command review and restore instructions. Read [source compatibility](docs/sources.md) before trying a launch. A store accepting a handoff does not establish how long the game ran.

## Layout and settings

Open **Settings** from the sidebar to choose Grid or List and the wide-window sidebar layout. Changes are saved immediately. You can also review game sources, restore hidden games, copy an older library and open the keyboard shortcuts there.

Grid and List share a Game Details pane on the right at window widths of 1020 logical pixels and up. It follows your selection. Choose **More actions → Game Details**, press Ctrl+D or use X on a controller to focus it. On narrower windows and in playlists, the same controls open a dialog. Use Up and Down to scroll, then Escape or B to return to the selected game.

Drag the **left edge of Game Details** to resize it. Drag right past 320 px to hide it and give the library the full width. Pull the handle on the right edge to reopen it, or click the handle to restore your previous width. When the pane is hidden, Ctrl+D or X opens it temporarily.

Drag the right edge of the navigation sidebar to resize it between 200 and 400 px. Both dividers remember their widths independently. A narrower window temporarily limits them to leave room for browsing. Press Escape during a drag to cancel. You can also Tab to either divider and use Left and Right for 16 px steps or Home and End for the limits. At the minimum Game Details width, press Right to hide it and Left to reopen it.

Below 1080 logical pixels, the sidebar button or Ctrl+B opens navigation over the library. Click outside it or press Escape to close it. Below 600 pixels the button moves to the header and the library gets the full window width. Returning to a wide window restores the saved preference. Click the scrollbar track to jump or drag the thumb to scroll. RetroArch entries use the system icon next to the game title.

The sort button opens a dropdown below the toolbar control. Choose **Last played**, **Date added** or **Title**. Use the arrow keys and Enter, or click an option. Escape and clicking outside close the menu without changing the order. Playlists keep their manual order.

Empty Playlists and Sources sections offer **New Playlist** and **Manage Sources**. If every game is hidden, Sources offers **View Hidden Games**. The grid has 32 logical pixels above the first cover and below the last title. The sidebar footer and gallery bar share a 64 px height, including the divider. The selected title and history stay in place when you switch input devices. Wide layouts show the history alongside the title. Import confirmations briefly take the place of play history. Undo stays available for the session or until another import commits.

## Steam Controller and gamepads

Install the SDL3 runtime (`libSDL3.so.0`) for controller input. Cartridges can read a mapped gamepad directly or use the virtual gamepad that Steam Input provides. No Steam account or Steamworks integration is required for direct input.

**If Steam reacts to the D-pad while Cartridges has focus**, hold the right-side **Menu / Start** button on the Steam Controller to switch the default desktop layout to **Gamepad** mode. Release it and try the D-pad. Hold Menu again to return to Desktop mode. With a custom layout, check **Steam → Settings → Controller → Desktop Layout** for the equivalent binding. See the [Steam Input desktop layout notes](https://wiki.archlinux.org/title/Steam#Steam_Input).

In **Cartridges → Settings → Input**, **Steam Input detected** means the virtual controller is available. **Steam Input active** means Cartridges received its most recent input from that gamepad. Switching back to the keyboard or mouse changes the status to detected even if the gamepad remains connected.

Use either stick or the D-pad to move. Button hints follow the last input you use. Connecting a controller alone leaves the keyboard prompts in place. Move the mouse, click, scroll or press a key to switch back. The launcher releases gamepads while its window is inactive. Release held controls after switching back to the launcher.

**Steam Controller touchpads** can move the selection while Steam Input handles the buttons. Look for **Swipe a touchpad to navigate** under **Settings → Input**. Swipe down on either pad to move down one row. The library scrolls when the selection reaches the edge of the view. Lift your finger before pressing a button. Taps alone never launch games.

Cartridges uses [finger positions from SDL](https://wiki.libsdl.org/SDL3/SDL_GetGamepadTouchpadFinger). If Steam's virtual gamepad lacks them, Cartridges can use the pads on a single physical Valve controller alongside a single Steam Input gamepad. It skips pairing when several controllers could match. Pad clicks still follow your Steam layout.

If you feel haptics but the swipe hint is missing, check that SDL can access the physical controller. As a fallback, map the pad to the right stick in Steam’s Gamepad layout. A mouse mapping controls the pointer.

Press **B** or move left from the first column to focus the sidebar. Move up or down to choose a section. Press **A** to open it or **B** or **Right** to return to the same game. The table uses Xbox labels. When SDL reports a different button layout, the on-screen prompts follow the device.

| Button | Action |
| --- | --- |
| A | Play the selected game, select a control or toggle a choice |
| B | Dismiss a dialog, clear a search, or move between the library and sidebar |
| X | Open Details, toggle favorite in Details, or toggle all import choices |
| Y | Edit playlist membership, open More in Details or for hidden games, create a playlist in the picker, or add a source folder in Import |
| LB / RB | Cycle through All Games, Favorites, playlists, populated sources and emulator systems. Hidden games require an explicit selection. |
| LT | Search the current section with the on-screen keyboard |
| RT | Open the sort dropdown. Move to an option and press A to apply it, or B or RT to cancel. |
| View (overlapping rectangles) | Show controller shortcuts |
| Menu (three lines) | Open Settings, save a form or confirm an import |

In **Search**, move to a character and press **A** to type. **X** deletes and **Y** adds a space. Results update as you type. Press **Menu** or **LT** to browse the results, or **B** to restore the previous query and selection. A physical keyboard also works. Use Enter to accept the query or Escape to cancel. Other text forms use the physical keyboard and the desktop file chooser handles paths.

For a Steam Input setup, Cartridges opts in to [SDL’s virtual gamepad support](https://github.com/libsdl-org/SDL/blob/release-3.4.22/src/joystick/SDL_gamepad.c#L3074-L3086) unless the session already sets `SDL_GAMECONTROLLER_ALLOW_STEAM_VIRTUAL_GAMEPAD`. The launcher leaves explicit preferences intact and removes its own default from commands it starts.

## Install for your desktop

From a desktop terminal in this checkout, run the following with GNU Make, Python 3 and GIO installed.

```sh
make refresh-gui
```

This installs **Cartridges (Native)** for your account and opens it through its desktop entry. Search for that name in your app launcher or run `~/.local/bin/cartridges-native`. The installer reuses an up-to-date release build and checks that the installed process holds the library lock. Close any older build using this library before refreshing. The GTK Cartridges installation stays available under its original name.

The installed launcher opens the same `.library/` as `scripts/run.sh`. Keep the checkout and its library in place. Installation and updates leave games and library contents alone. On a fresh checkout, follow the import instructions above to populate the library.

| Command | Result |
| --- | --- |
| `make install-user` | Install the executable and launcher under `~/.local` and put the desktop entry and icon in the XDG data directory. |
| `make uninstall-user` | Remove the native installation and keep the library. |
| `make deploy-local` | Install only under `target/local`. Start it with `./target/local/bin/cartridges-native`. |
| `make test-deploy` | Test installation, upgrade, desktop launch arguments and removal in a temporary home directory. Requires desktop-file-utils. |

## Try the design

```sh
cargo build --locked
scripts/demo.sh
scripts/demo.sh --friends
```

Each demo starts with 12 visible games and two hidden games in temporary XDG directories, simulates Play and discards changes on exit. Use Import Games to preview six more titles. The optional friends example uses one synthetic, expiring snapshot. The normal app has no friends integration or status slot. Neither mode requests account data.

The [Figma frames](docs/spec.md) supplied the control icons and visual references. Reference covers and avatars stay in the local, ignored `.fixtures/` directory. Without those files, the demo uses title placeholders and initials. The launcher embeds Noto Sans Regular and Medium. Install the full Noto Sans family for the requested heavier weights. The adapted GPUI input and embedded fonts have notices in `licenses/`.

## Keyboard

| Keys | Action |
| --- | --- |
| F1, Tab, Shift+Tab | Shortcuts, next control, previous control |
| Ctrl+K, Escape | Search, dismiss a layer or clear search |
| Arrows, Enter | Select a game, play the focused game |
| Ctrl+B, Ctrl+1, Ctrl+2 | Toggle navigation, grid, list |
| Ctrl+D | Focus Game Details |
| Ctrl+N, Ctrl+E, Ctrl+I | Add, edit, import |
| Ctrl+F, Ctrl+H | Favorite, hide or restore |
| Ctrl+Shift+N, Ctrl+P | New playlist, edit membership for the selected game |
| Arrows, Space, Ctrl+Enter | Move in a picker, toggle a choice, confirm |
| Alt+Up, Alt+Down | Move a playlist entry with search cleared |
| Ctrl+Z | Undo a recent removal or the current import |

## Sharing GPUI components with Tributary

The `crates/fluid-ui` workspace crate provides layout helpers, separators, SVG glyphs, switches, a sidebar footer, compact sidebar state and a draggable scrollbar. Each app supplies its theme, commands and storage. Cartridges builds independently.

With a local Tributary checkout, run `./scripts/tributary-ui.sh` to apply the adapter in a temporary copy and run Tributary’s GUI tests. The default checkout is `../fluidaudio/tributary`. An optional final argument specifies another path.

To opt into shared development, run `./scripts/tributary-ui.sh --apply` from Cartridges. It checks the patches, creates a relative link at `crates/fluid-ui` and updates Tributary's Cargo files and UI helpers. Both projects then build the same source. Routing uses the shared footer height for its expanded sidebar and the floating toggle when collapsed. Rerunning the command upgrades an earlier link or leaves a current link unchanged. The script leaves installed apps alone. This local link requires both checkouts. For independent distribution, replace the link with a pinned dependency or vendor the crate.

## Storage and packaging

The provisional application ID is `io.github.jsalopek.Cartridges`. Under that subdirectory, the XDG data root holds the SQLite library, backups and managed covers. The config root holds `view.json`. The cache root holds disposable thumbnails. Defaults are `~/.local/share`, `~/.config` and `~/.cache` respectively. Close the app before backing up or restoring its data directory.

```sh
scripts/package-native.sh
tar -xzf "target/cartridges-linux-$(uname -m).tar.gz"
"cartridges-linux-$(uname -m)/bin/cartridges"
```

The archive contains a local prefix with a binary, desktop entry, icon, documentation and notices. Extraction makes no desktop registration changes. The desktop entry expects `cartridges` on PATH. Remove the extracted prefix to remove this build. Your library remains under the XDG data root.

See [verification and release gaps](docs/verification.md) for tests, measured timings and restrictions on release use.
