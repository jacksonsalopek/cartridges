# Integration verification

Tested 30 December 2026 on Arch Linux x86-64 with an AMD Ryzen 9 9950X3D, 32 logical CPUs, Rust 1.92.0, SQLite 3.55.0 and GPUI 0.2.2. This is a native integration build. The [release gates](spec.md#release-gates) still require a desktop, store clients and assistive technology.

## Reproduce

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace --all-targets
cargo test --locked --lib native_xdg_handoff -- --ignored
cargo test --locked --release --test performance -- --ignored --nocapture
scripts/test-ui.sh
make test-deploy
desktop-file-validate packaging/io.github.jsalopek.Cartridges.desktop
scripts/package-native.sh
```

Run the normal build or tests first to populate Cargo's cache. The headless script uses Bash, Python 3, GNU patch and the locked GPUI source. It copies the application and GPUI into a temporary directory, enables the test backend with the Linux text system, and removes the copy on exit. The patch avoids extra network and Git test dependencies and records paint operations. Production builds use the unmodified crate.

All 96 non-ignored workspace tests passed. The two ignored tests passed separately. The XDG handler test needs GIO, xdg-open and update-desktop-database. It creates temporary handlers and does not invoke the installed stores.

## Acceptance evidence

| Gate | Exercised locally | Still to verify |
| --- | --- | --- |
| UI-01 to UI-03 | GPUI mouse and keyboard input at 100% and 150%, six, seven, nine and ten columns, actual clipped cover bounds and source images, selection, two hover clicks, search, list, hide and restore | Native compositor rendering and IME interaction |
| Gamepad | SDL3 virtual joystick hotplug, neutral state, repeated direction, startup and refocus suppression. GPUI verified keyboard, mouse, wheel, disconnection, inactive window, dialogs, focus and simulated Play. An isolated virtual device with Valve IDs `28de:11ff` also exercised the SDL polling thread, UI delivery, connection status, navigation, Settings and disconnect against a read-only local library. | Physical Steam Controller input, desktop mappings and controller handoff to a running game |
| IMP-01 to IMP-03 | 12 visible and two hidden titles, six new, 18 after rescan, Balatro selected, prior view restored on undo. The source settings flow adds a Steam manifest, detaches a two-game Lutris folder and clicks Retry after restoring access. It checks stable selection, refresh on return, cancellation and suppression of undone additions. | Current clients, removable drives and portal access |
| EDIT-01 | Per-field resets, explicit empty developer, concurrent provider refresh, Cancel, Save Changes and reopening the database. Synthetic tests cover optional Steam metadata, truncated records and shards. | Live Steam cache variants |
| PAD-01 | First-column Left, sidebar focus and return by ID, X for Details, Y for Playlists, dialog dismissal, held activation and unplugging. | Physical controller and printed button labels |
| Local library and emulators | Isolated first-run import, duplicate prevention, migrated settings, opaque WebP strips, native and Flatpak playlists, missing cores and PS3 path recovery. A read-only GPUI run checked source and system filtering and repeat discovery. A disposable copy sent Play from each of ten system views to an isolated argument recorder and verified each core and content path. | Native game sessions, Flatpak file access and execution of external emulator launchers |
| PL-01 and PL-02 | Multiple memberships, canceled edits, moving entries by keyboard, persistence on reopen, revision conflicts, hidden positions and deletion | Long pointer drags on a live desktop |
| RUN-01 | Direct child process with quoted arguments, exit timing, registration races, failures, timeout, late delivery and four disposable URI handlers | Real client dispatch and game launch for each package |
| MIG-01 | Synthetic records written in the release format, staged validation, interruption, retry, unchanged input, restored SQLite backup and bounded artwork | Additional historical formats and rollback between native releases |
| SOC-01 | No indicator by default. A simulated snapshot shows two matching and two other friends. Tests exercise a change of game, expiry, cache eviction, denial and late responses | Live integration is excluded |
| A11Y-01 | Keyboard import, Play and reorder at both scales. A private GDBus peer verified AT-SPI window discovery and announcements | Orca and reduced-motion desktop testing. The bridge exposes an application and window with announcements, without a separate accessible node for every control |

Compare the PNGs and bounds logs in `target/previews/1/` and `target/previews/1.5/` with the linked [Figma frames](spec.md#library-and-navigation). These previews rasterize GPUI quads, glyphs and images in software. GPU filtering, shadows, font availability and subpixel rounding can alter the result. At 1280 × 760 the first row starts at x=278 with the sidebar expanded and x=87 with it collapsed, with 166 and 170 px steps respectively. At 1845 × 760 the corresponding starts are x=295.5 and x=114.5. Both advance by 170 logical pixels. All start at y=126 and use 150 × 225 covers. A pixel comparison checks the full Game Details pane across Grid and List. The keyboard test resizes the reading view into a narrow dialog and back. The controller test compares the expanded pane pixel for pixel with the handle opening, checks the animation in both directions and verifies that the pane stays in the Gallery at 360 × 480. It checks that the D-pad and left stick browse the Gallery while the right stick scrolls the active view in fractional pixels without changing selection. It checks the cover and selection border at 0, 80 and 160 ms and verifies the sidebar shortcut in docked and mobile layouts. It also covers returning to a previously open bar, handing focus back to the mouse and keyboard, and opening the playlist dialog. The responsive tests cover 720 × 480, 390 × 730 and the new 360 × 480 minimum. They check the 6 px sprite radius, drawer toggles and dismissal, desktop preferences, keyboard activation in Settings, editor focus scrolling, clicking the scrollbar in grid and list views and releasing a drag outside the track. Bounds tests check the gallery’s final 32 px inset and the alignment of its 64 px bar with the sidebar footer in expanded, collapsed, narrow, empty and import views. A pixel comparison verifies that the selected title and play history stay in place across keyboard and controller input. Empty-state tests activate both New Playlist and Manage Sources from the sidebar. The controller test uses an isolated fixture and simulated launches. Its Settings image shows the injected Steam Input connection. The mock friends control requires the isolated demo. Remote and animated cover controls stay hidden.

### Sidebar and controller checks

The headless flows check playlist expansion with a pointer, keyboard and controller. The RetroArch flow opens the systems dialog from the collapsed sidebar and the compact drawer. It checks dismissal, selection by pointer and controller, and the saved desktop layout. The desktop flow checks the sidebar button and arrow at the same coordinates before and after toggling. It clicks near the right edge of the button twice on a wide window and checks the header toggle in both the narrow library and Import Games.

The README uses the demo captures in `target/previews/1.5/`. With the local cover fixtures available, refresh the screenshots after running `scripts/test-ui.sh`.

```sh
cp target/previews/1.5/expanded-details.png docs/images/library.png
cp target/previews/1.5/cover-grid.png docs/images/cover-grid.png
cp target/previews/1.5/desktop-list.png docs/images/desktop-list.png
cp target/previews/1.5/playlist-reordered.png docs/images/playlist.png
cp target/previews/1.5/controller-small.png docs/images/list.png
cp target/previews/1.5/controller-list-details.png docs/images/details.png
cp target/previews/1.5/phone-details.png docs/images/mobile-details.png
cp target/previews/1.5/controller-search-mobile.png docs/images/search.png
```

The resize test checks the sidebar divider and bottom bar handle for preview, release, cancellation, keyboard steps, size limits, saved preferences and keeping the final game visible. It also checks toggling Game Details, dragging the handle vertically, scrolling the Gallery and details independently, and temporarily focusing hidden details.

The desktop flow checks cover padding, the centered handle and the right scrollbar in Grid and List. It advances the clock to the midpoint of the animation, checks that Play stays fixed and reverses the animation with the keyboard. With cover fixtures, it samples the action row before, during and after expansion to verify the gradient fades across the whole bar. The mobile checks cover sizing, drag cancellation, scrolling to launch settings, reaching Edit with the keyboard and collapsing the pane at 360 × 480.

The search and sort flow checks live typing, grapheme deletion, restoring a canceled query and selection, handling zero results, switching input devices, dropdown placement, held keys and dismissal over a Play button. The compact shortcut sheet shows all three View and Menu glyphs at 360 × 480.

The native schema upgrade test opens a version 1 fixture read-only, checks that a competing desktop lock prevents an upgrade, then verifies the version 1 backup and reopens the upgraded database. Library tests also cover per-profile exclusions, stale scans and permission loss. These checks use disposable databases.

The SDL tests exercise a virtual controller with two touchpads. They cover tracking and release, duplicate stick movement, multi-touch, triggers, chords and reconnects. The polling tests check right-stick dead zone, variable scroll speed and elapsed time independently of directional repeat. A paired test uses SDL virtual devices with the Steam Controller Puck and Steam Input IDs (`28de:1304` and `28de:11ff`). It checks a right-pad swipe immediately after a mapped D-pad press, mirrored stick suppression, ambiguous pairing and disconnects in both directions. The headless controller flow checks that a downward step brings an offscreen row into view.

An isolated run connected those two virtual devices to the polling thread and a 1280 × 480 GPUI test window at both scales. A downward right-pad swipe moved the selection from the second game to the eighth and scrolled about 280 logical pixels. Swiping up returned to the second game and the top of the grid. Disconnecting the receiver removed the swipe hint and left the virtual D-pad working. No game launched.

A separate read-only run exercised sidebar dragging, sorting by title and controller search against a populated local library at both scales. The database and preferences had identical checksums before and after the run. Physical touchpad input and custom Steam desktop layouts still need a live controller check.

## Adversarial review

The library, source and recovery implementations were developed in parallel in separate Git worktrees. Each implementer examined another implementation. The recovery reviewer checked persistence and later the AT-SPI work. The library reviewer checked source discovery and launch. The source reviewer checked migration and artwork. Separate UI checks exercised the assembled application. Fixes covered stale writes, read-only WAL handling, interrupted operations, launch reservation before dispatch, command review on reset, disabled source aliases and focus after keyboard actions. The RetroArch discovery and launch implementations received independent cross-review in two more worktrees. A separate review covered migration and the local import command. Fixes included checking the source profile, handling missing desktop applications, rejecting ambiguous disc paths and protecting the existing library on repeat import. The scrollbar, settings and icon worktrees were reviewed in turn by the settings, icon and scrollbar implementers. The reviews identified an ambiguous silhouette and offscreen keyboard focus. Both were corrected. Another three worktrees covered the sidebar footer and empty states, gallery padding and SDL3 devices. Cross-review caught a subpixel scrollbar, shutdown handling and a risk of launching from the wrong focus. The fixes were retested. All implementation worktrees were merged and removed.

The sidebar resize, touchpad and sorting changes used three independent worktrees with a separate reviewer for each. Review caught a stale swipe after a finger lift, an ambiguous SDL read, repeated Enter selecting a sort option, and clipping in list view. Review of the integrated controller keyboard caught Enter overriding the focused Cancel button and Tab visiting all 40 character keys. The fixes passed repeat checks before cleanup.

The optional Tributary adapter was tested against a disposable copy of its GUI at revision `e1e98c7`. Its 113 GUI tests passed using the same `fluid-ui` crate. Headless GPUI comparisons of Routing at 1180 × 760, 480 × 640 and 360 × 420 showed changes confined to the bottom 64 px at 1× and 1.5×. The expanded and floating toggles shared a vertical center. This check used an in-memory model. The sandbox blocked the private D-Bus socket for the full desktop harness. Run `scripts/tributary-ui.sh` with the matching checkout and its build prerequisites to repeat this check.

## Sharing GPUI components with Tributary

The `crates/fluid-ui` workspace crate provides layout helpers, separators, SVG glyphs, switches, a sidebar footer, compact sidebar state and a draggable scrollbar. Each app supplies its theme, commands and storage. Cartridges builds independently.

With a local Tributary checkout, run `./scripts/tributary-ui.sh` to apply the adapter in a temporary copy and run Tributary’s GUI tests. The default checkout is `../fluidaudio/tributary`. An optional final argument specifies another path.

To opt into shared development, run `./scripts/tributary-ui.sh --apply` from Cartridges. It checks the patches, creates a relative link at `crates/fluid-ui` and updates Tributary's Cargo files and UI helpers. Both projects then build the same source. Routing uses the shared footer height for its expanded sidebar and the floating toggle when collapsed. Rerunning the command upgrades an earlier link or leaves a current link unchanged. The script leaves installed apps alone. This local link requires both checkouts. For independent distribution, replace the link with a pinned dependency or vendor the crate.

## Performance sample

One release-mode process created a temporary 10,000-entry Steam fixture. The measurements below use repeated database opens and in-memory filters with warm system caches. They exclude process startup, drawing, compositor scheduling, thumbnail decoding and external games.

| Operation | Samples | p50 | p95 |
| --- | ---: | ---: | ---: |
| Open library, load snapshot and order | 30 | 16.12 ms | 18.82 ms |
| Filter and order | 100 | 0.281 ms | 0.712 ms |
| Look up current game and profile | 100 | 11.34 µs | 12.47 µs |

These measurements cover only part of each interaction. No native display connection was available and Xvfb could not bind its display socket. Before release, record laptop, GPU, driver, compositor, client versions and package. Repeat on Wayland and X11 with a warm thumbnail cache. Measure 30 cold process starts through keyboard readiness, 100 searches through visible results, 30 seconds of continuous scrolling at 60 Hz and 100 simulated launches through first feedback. Compare p95 with 1.5 s, 100 ms, 16.7 ms and 100 ms respectively.

## Desktop installation

`make test-deploy` uses an isolated home, XDG roots and desktop entry. It checks the upgrade from a single pixmap to the hicolor icons, compares the installed release against the build, runs a read-only scan, sends a GIO launch to an argument recorder, checks process identification using a disposable lock, then verifies uninstall preserves the library and the original GTK entry. The checkout-local deployment was also scanned with a populated library. Native window startup requires a compositor connection and remains unverified in the workspace sandbox.

## Package matrix

| Environment | Status |
| --- | --- |
| Native Linux x86-64 | Release binary built locally. The unpackable prefix uses system libraries. See [source contracts and client testing](sources.md) and [restore steps](migration.md#recovery). |
| Native launcher with Flatpak store data | Discovery considers conventional data directories. Actual URI delivery depends on the registered host handler. |
| Flatpak launcher | Unqualified. Direct host executables are unsupported. Test portal URI handoff and user-selected roots under restricted permissions before proposing a package. |

No public distribution was performed. Review the working name, application ID, licenses, icons and redistribution rights before publication. The archive includes the README screenshots of the demo library. It excludes the individual cover and avatar fixtures, user libraries and credentials.
