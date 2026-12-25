# Contributing

1. Start your branch from `develop`.
2. Run the checks below.
3. Open the pull request against `develop`. `main` only holds released versions.

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Tests

`cargo test` runs everything in a few seconds. It needs no desktop and no broker, and never touches your own settings.

| Kind | Where | Use it for |
|---|---|---|
| Unit | At the bottom of the file it tests | Rules, limits and calculations |
| End-to-end | `src/ui/e2e/` | What a user does: click, type, connect, restart |
| Speed and memory | `src/ui/e2e/performance.rs` | Memory that keeps growing, a window that gets slow |

- Every new feature gets an end-to-end test. Every bug fix gets a test that fails without the fix.
- End-to-end tests start the real app window and a small broker (`broker.rs`). `TestApp` in `app.rs` clicks and types.
- A control is found by its `debug_selector`. Add one to a new button; release builds leave it out.
- The broker can misbehave on purpose: add a `Fault` in `broker.rs`. `TlsDoor` in `tls.rs` puts TLS in front of it.
- Wait with `wait_until`, never with a fixed sleep.

Run one group with `cargo test e2e`.

### Random input

Tests with `random` in their name try input that nobody thought of, see `src/random.rs`. A failed test prints the seed; the same seed always gives the same input. To try more, run `RANDOM_ROUNDS=20 cargo test random`.

### The finished download

`packaging/<system>/smoke-test.sh` starts the real download. On Linux it also opens a saved connection to a real Mosquitto broker, gets a message, and connects again after the broker restarts. On Windows and macOS it only checks that the window opens.

The files in `packaging/smoke-test/` are saved in the format of version 0.1.0, to check that an update keeps the user's connections. Don't change them when the format changes; add new ones.

### Video of a test

On Linux, an end-to-end test can record itself, to show that a feature works:

```sh
VIDEO=1 cargo test the_name_of_the_test
```

The video is `target/videos/<test>.webm`. The `.png` next to it shows one picture per second. This needs `ffmpeg` and Vulkan, but no desktop; without a graphics card, install Mesa's software Vulkan (`mesa-vulkan-drivers`). CI does not make videos.

## Lint rules

The rules are in `Cargo.toml` under `[lints]`, and they are strict on purpose. The app must not contain code that can crash, such as `unwrap()` or `list[index]`; tests may.

Fix the code instead of switching a rule off. If a rule is really wrong in one place, put `#[expect(clippy::rule, reason = "...")]` there.

## Linux libraries

Fedora:

```sh
sudo dnf install gcc gcc-c++ clang cmake pkgconf-pkg-config \
  freetype-devel fontconfig-devel libxcb-devel libxkbcommon-devel \
  libxkbcommon-x11-devel wayland-devel openssl-devel alsa-lib-devel \
  vulkan-loader-devel
```

Debian and Ubuntu:

```sh
sudo apt install build-essential clang cmake pkg-config \
  libfreetype-dev libfontconfig-dev libxcb1-dev libxkbcommon-dev \
  libxkbcommon-x11-dev libwayland-dev libssl-dev libasound2-dev \
  libvulkan-dev
```

## Test data

With [uv](https://docs.astral.sh/uv/) installed, this starts a local broker and publishes sample topics to it. Then connect the app to `localhost:1883`.

```sh
uvx --with paho-mqtt --with amqtt python scripts/publish_test.py --serve
```

Add `--help` for more options, such as using a broker that is already running.

## Where to change things

| File | Contains |
|---|---|
| `src/config.rs` | Limits, timeouts and defaults |
| `src/ui/style.rs` | Sizes, widths and borders |
| `src/ui/logo.svg`, `packaging/linux/mqttoxide.svg` | The logo in the app and the system icon; keep the shapes the same |
| `packaging/windows/mqttoxide.ico`, `packaging/macos/mqttoxide.icns` | The same icon for Windows and macOS, made from the `.svg` |

## AppImage

```sh
packaging/linux/build-appimage.sh
```

The result is in `dist/`. It only runs on systems at least as new as yours, so share the one from CI instead.

The Windows and macOS downloads are made by `packaging/windows/build-exe.sh` and `packaging/macos/build-dmg.sh`, each on its own system. They are not signed, because that needs a paid account.

## License texts

The app shows `packaging/licenses/LICENSES.txt` under **Licenses** in the menu. After adding, updating or removing a library, update it on Linux and commit the result:

```sh
packaging/licenses/update.sh
```

A library with a new kind of license stops the script. Check that license first, then add it to `packaging/licenses/about.toml`.

## CI

| File in `.github/workflows/` | Runs on | Does |
|---|---|---|
| `tests.yml` | Every pull request and every push to `develop` | Linux, in two jobs: formatting and linter; unit tests and then end-to-end tests |
| `tests-windows-macos.yml` | A pull request to `main`, or by hand | Linter and all tests on Windows and macOS |
| `release.yml` | A published release, by hand, or a pull request to `main` | The downloads for Linux, Windows and macOS, and whether they start. A release gets them added; otherwise you find them under **Artifacts** of the run |
| `security.yml` | Every Monday, by hand, or a pull request that changes the libraries | Known security problems in the libraries. If one does not affect the app, add it to `deny.toml` with the reason. Also checks that the license texts are up to date |

A pull request to `main` is the last gate before a release, so it runs everything: all tests on all three systems, 20 times as much random input, the downloads and whether they start, and the check of the libraries. Only merge it when every check is green.

## Releases

1. Set `version` in `Cargo.toml`, run `cargo build` to update `Cargo.lock`, and commit both.
2. Merge `develop` into `main`.
3. Publish a GitHub release with the tag `v` plus that version, such as `v0.1.0`. CI adds the downloads for Linux, Windows and macOS.

CI stops if the tag and the version differ.
