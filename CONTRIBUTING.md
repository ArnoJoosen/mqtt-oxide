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

- Every new feature gets an end-to-end test. Every bug fix gets a test that fails without the fix.
- End-to-end tests start the real app window and a small broker (`broker.rs`). `TestApp` in `app.rs` clicks and types.
- A control is found by its `debug_selector`. Add one to a new button; release builds leave it out.
- The broker can misbehave on purpose: add a `Fault` in `broker.rs`. `TlsDoor` in `tls.rs` puts TLS in front of it.
- Wait with `wait_until`, never with a fixed sleep.

Run one group with `cargo test e2e`.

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

## AppImage

```sh
packaging/linux/build-appimage.sh
```

The result is in `dist/`. It only runs on systems at least as new as yours, so share the one from CI instead.

## CI

Every pull request and every push to `develop` checks the formatting, runs the linter and runs all tests. The AppImage is only built for a release, or when you start CI by hand; then you find it under **Artifacts** of the run. If a test fails, no AppImage is made.

The steps are in `.github/workflows/ci.yml`.

## Releases

1. Set `version` in `Cargo.toml`, run `cargo build` to update `Cargo.lock`, and commit both.
2. Merge `develop` into `main`.
3. Publish a GitHub release with the tag `v` plus that version, such as `v0.1.0`. CI adds the AppImage.

CI stops if the tag and the version differ.
