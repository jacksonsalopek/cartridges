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

All 87 non-ignored workspace tests passed. The two ignored tests passed separately. The XDG handler test needs GIO, xdg-open and update-desktop-database. It creates temporary handlers and does not invoke the installed stores.

## Acceptance evidence

| Gate | Exercised locally | Still to verify |
| --- | --- | --- |
| UI-01 to UI-03 | GPUI mouse and keyboard input at 100% and 150%, six and seven columns, actual clipped cover bounds and source images, selection, two hover clicks, search, list, hide and restore | Native compositor rendering and IME interaction |
| Gamepad | SDL3 virtual joystick hotplug, neutral state, repeated direction, startup and refocus suppression. GPUI verified keyboard, mouse, wheel, disconnection, inactive window, dialogs, focus and simulated Play. An isolated virtual device with Valve IDs `28de:11ff` also exercised the SDL polling thread, UI delivery, connection status, navigation, Settings and disconnect against a read-only local library. | Physical Steam Controller input, desktop mappings and controller handoff to a running game |
| IMP-01 and IMP-02 | 12 visible and two hidden titles, six new, 18 after rescan, Balatro selected, prior view restored on undo. Tests cover a failed source, disabled folder aliases, moved roots, duplicates and concurrent commits | Current client versions, permissions and portal folder selection |
| Local library and emulators | Isolated first-run import, duplicate prevention, migrated settings, opaque WebP strips, native and Flatpak playlists, missing cores and PS3 path recovery. A read-only GPUI run checked source and system filtering and repeat discovery. A disposable copy sent Play from each of ten system views to an isolated argument recorder and verified each core and content path. | Native game sessions, Flatpak file access and execution of external emulator launchers |
| PL-01 and PL-02 | Multiple memberships, canceled edits, moving entries by keyboard, persistence on reopen, revision conflicts, hidden positions and deletion | Long pointer drags on a live desktop |
| RUN-01 | Direct child process with quoted arguments, exit timing, registration races, failures, timeout, late delivery and four disposable URI handlers | Real client dispatch and game launch for each package |
| MIG-01 | Synthetic records written in the release format, staged validation, interruption, retry, unchanged input, restored SQLite backup and bounded artwork | Additional historical formats and rollback between native releases |
| SOC-01 | No indicator by default. A simulated snapshot shows two matching and two other friends. Tests exercise a change of game, expiry, cache eviction, denial and late responses | Live integration is excluded |
| A11Y-01 | Keyboard import, Play and reorder at both scales. A private GDBus peer verified AT-SPI window discovery and announcements | Orca and reduced-motion desktop testing. The bridge exposes an application and window with announcements, without a separate accessible node for every control |

Compare the PNGs and bounds logs in `target/previews/1/` and `target/previews/1.5/` with the linked [Figma frames](spec.md#library-and-navigation). These previews rasterize GPUI quads, glyphs and images in software. GPU filtering, shadows, font availability and subpixel rounding can alter the result. At 1280 × 760 the expanded first row starts at x=278 and advances by 166 logical pixels. The collapsed row starts at x=87 and advances by 170. Both start at y=126 and use 150 × 225 covers. The responsive tests cover 720 × 480, 390 × 730 and the new 360 × 480 minimum. They check the 6 px sprite radius, drawer toggles and dismissal, desktop preferences, keyboard activation in Settings, editor focus scrolling, clicking the scrollbar in grid and list views and releasing a drag outside the track. Bounds tests check the gallery’s final 32 px inset and the alignment of its 64 px bar with the sidebar footer in expanded, collapsed, narrow, empty and import views. A pixel comparison verifies that the selected title and play history stay in place across keyboard and controller input. Empty-state tests activate both New Playlist and Import Games from the sidebar. The controller test uses an isolated fixture and simulated launches. Its Settings image shows the injected Steam Input connection. The mock friends control requires the isolated demo. Remote and animated cover controls stay hidden.

### Sidebar and controller checks

The five headless UI flows passed at both scales. The resize test checks drag preview, release, cancellation, keyboard steps, minimum and maximum widths, restoring the saved preference and keeping the final game visible when the column count changes. The search and sort flow checks live typing, grapheme deletion, restoring a canceled query and selection, handling zero results, switching input devices, dropdown placement, held keys and dismissal over a Play button. The compact shortcut sheet shows all three View and Menu glyphs at 360 × 480.

The SDL tests exercise a virtual controller with two touchpads. They cover tracking and release, duplicate stick movement, multi-touch, triggers, chords and reconnects. A separate read-only run exercised sidebar dragging, sorting by title and controller search against a populated local library at both scales. The database and preferences had identical checksums before and after the run. Physical touchpad input and custom Steam desktop layouts still need a live controller check.

## Adversarial review

The library, source and recovery implementations were developed in parallel in separate Git worktrees. Each implementer examined another implementation. The recovery reviewer checked persistence and later the AT-SPI work. The library reviewer checked source discovery and launch. The source reviewer checked migration and artwork. Separate UI checks exercised the assembled application. Fixes covered stale writes, read-only WAL handling, interrupted operations, launch reservation before dispatch, command review on reset, disabled source aliases and focus after keyboard actions. The RetroArch discovery and launch implementations received independent cross-review in two more worktrees. A separate review covered migration and the local import command. Fixes included checking the source profile, handling missing desktop applications, rejecting ambiguous disc paths and protecting the existing library on repeat import. The scrollbar, settings and icon worktrees were reviewed in turn by the settings, icon and scrollbar implementers. The reviews identified an ambiguous silhouette and offscreen keyboard focus. Both were corrected. Another three worktrees covered the sidebar footer and empty states, gallery padding and SDL3 devices. Cross-review caught a subpixel scrollbar, shutdown handling and a risk of launching from the wrong focus. The fixes were retested. All implementation worktrees were merged and removed.

The sidebar resize, touchpad and sorting changes used three independent worktrees with a separate reviewer for each. Review caught a stale swipe after a finger lift, an ambiguous SDL read, repeated Enter selecting a sort option, and clipping in list view. Review of the integrated controller keyboard caught Enter overriding the focused Cancel button and Tab visiting all 40 character keys. The fixes passed repeat checks before cleanup.

The optional Tributary adapter was tested against a disposable copy of its GUI at revision `e1e98c7`. Its 113 GUI tests passed using the same `fluid-ui` crate. Headless GPUI comparisons of Routing at 1180 × 760, 480 × 640 and 360 × 420 showed changes confined to the bottom 64 px at 1× and 1.5×. The expanded and floating toggles shared a vertical center. This check used an in-memory model. The sandbox blocked the private D-Bus socket for the full desktop harness. Run `scripts/tributary-ui.sh` with the matching checkout and its build prerequisites to repeat this check.

## Performance sample

One release-mode process created a temporary 10,000-entry Steam fixture. The measurements below use repeated database opens and in-memory filters with warm system caches. They exclude process startup, drawing, compositor scheduling, thumbnail decoding and external games.

| Operation | Samples | p50 | p95 |
| --- | ---: | ---: | ---: |
| Open library, load snapshot and order | 30 | 15.53 ms | 16.07 ms |
| Filter and order | 100 | 0.333 ms | 0.709 ms |
| Look up current game and profile | 100 | 11.43 µs | 12.76 µs |

These measurements cover only part of each interaction. No native display connection was available and Xvfb could not bind its display socket. Before release, record laptop, GPU, driver, compositor, client versions and package. Repeat on Wayland and X11 with a warm thumbnail cache. Measure 30 cold process starts through keyboard readiness, 100 searches through visible results, 30 seconds of continuous scrolling at 60 Hz and 100 simulated launches through first feedback. Compare p95 with 1.5 s, 100 ms, 16.7 ms and 100 ms respectively.

## Desktop installation

`make test-deploy` uses an isolated home, XDG roots and desktop entry. It checks the installed release against the build, runs a read-only scan, sends a GIO launch to an argument recorder, checks process identification using a disposable lock, then verifies uninstall preserves the library and the original GTK entry. The checkout-local deployment was also scanned with a populated library. Native window startup requires a compositor connection and remains unverified in the workspace sandbox.

## Package matrix

| Environment | Status |
| --- | --- |
| Native Linux x86-64 | Release binary built locally. The unpackable prefix uses system libraries. See [source contracts and client testing](sources.md) and [restore steps](migration.md#recovery). |
| Native launcher with Flatpak store data | Discovery considers conventional data directories. Actual URI delivery depends on the registered host handler. |
| Flatpak launcher | Unqualified. Direct host executables are unsupported. Test portal URI handoff and user-selected roots under restricted permissions before proposing a package. |

No public distribution was performed. Review the working name, application ID, licenses, icons and redistribution rights before publication. The archive excludes fixture images, user libraries and credentials.
