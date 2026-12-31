# Contributing to Cartridges

[Search existing issues](https://github.com/jacksonsalopek/cartridges/issues) for a matching report or idea. If you find one, add the details that would help someone reproduce the problem or understand your use case.

## Report a bug

[Open a bug report](https://github.com/jacksonsalopek/cartridges/issues/new?title=Bug%20report%20%E2%80%94%20) with the steps you took, what you expected and what happened. Include your Linux distribution, desktop, Wayland or X11 session, and the build or Git commit you tested.

- For missing games or launch failures, include the store or emulator, how you installed it and whether the game launches directly there.
- For layout issues, include the window size, display scale and a screenshot if possible.
- For controller issues, include the device and what **Settings → Input** shows.

Remove personal information, account details and private paths from logs and screenshots. A small example with invented records is useful for import problems.

## Suggest a feature

[Open a feature request](https://github.com/jacksonsalopek/cartridges/issues/new?title=Feature%20request%20%E2%80%94%20) describing what you want to do, how you do it today and where you get stuck. A concrete example helps, especially if the change affects more than one input device.

## Try changes in the demo

Follow the [build instructions](docs/installation.md#run-from-a-checkout). From the repository root, build the debug launcher and start a disposable library.

```sh
cargo build --locked
./scripts/demo.sh
```

The demo uses temporary XDG directories, simulates Play and discards changes on exit. It starts with 12 visible games and two hidden games. **Import Games** previews six more. A fresh checkout shows title placeholders and initials. Local covers and avatars belong in the Git-ignored `.fixtures/` directory.

Use `./scripts/demo.sh --friends` to test an expiring snapshot of simulated activity. That feature is available only in the demo. For README images, use the [headless screenshot instructions](docs/verification.md#sidebar-and-controller-checks).

## Test and submit changes

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace --all-targets
```

Choose the additional checks that match your change.

| Area | Check |
| --- | --- |
| Interface or input | `./scripts/test-ui.sh` runs headless flows at 100% and 150% scale. Check the images in `target/previews/`. |
| Installer | `make test-deploy` exercises upgrades, launch arguments and removal in a temporary home. It needs desktop-file-utils. |
| Checkout-local deployment | `make deploy-local` installs under `target/local`. Start `./target/local/bin/cartridges-native` to open the checkout’s persistent library. |
| Packaging | [Build and inspect the native archive](docs/installation.md#native-archive). |
| Shared GPUI controls | See [testing with Tributary](docs/verification.md#sharing-gpui-components-with-tributary). |

The [verification notes](docs/verification.md) cover test dependencies, additional checks and known gaps. In your pull request, describe the change, link any related issue and list what you tested. For visible changes, include before and after screenshots.
