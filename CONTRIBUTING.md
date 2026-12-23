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

The Windows and macOS downloads are made by `packaging/windows/build-zip.sh` and `packaging/macos/build-dmg.sh`, each on its own system. They are not signed, because that needs a paid account.

## CI

| File in `.github/workflows/` | Runs on | Does |
|---|---|---|
| `tests.yml` | Every pull request and every push to `develop` | Linux, in two jobs: formatting and linter; unit tests and then end-to-end tests |
| `tests-windows-macos.yml` | A pull request to `main`, or by hand | Linter and all tests on Windows and macOS |
| `release.yml` | A published release, by hand, or a pull request to `main` that changes the packaging | The Linux tests, then the downloads for Linux, Windows and macOS. A release gets them added; otherwise you find them under **Artifacts** of the run |

If the Linux tests fail, nothing is built. So merge into `main` only when Windows and macOS pass too.

## Releases

1. Set `version` in `Cargo.toml`, run `cargo build` to update `Cargo.lock`, and commit both.
2. Merge `develop` into `main`.
3. Publish a GitHub release with the tag `v` plus that version, such as `v0.1.0`. CI adds the downloads for Linux, Windows and macOS.

CI stops if the tag and the version differ.
