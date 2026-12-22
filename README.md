# MqttOxide

A desktop MQTT client built with Rust, GPUI, and gpui-component for exploring topics and inspecting messages.

Early development. Publishing and message history are not implemented yet.

## Features

- Saved connection profiles with username/password authentication and optional TLS, each opening in its own tab and shown with a generated GitHub-style avatar.
- Live topic tree with resizable panels; `$SYS` topics start collapsed.
- Message inspector with payload size, QoS, retained status, and message counts.
- Collapsible JSON objects and arrays, a raw view, and copy controls for payloads and individual values.
- An optional activity side panel (toggle in the inspector header) with an arrival timeline for the selected topic, one bar per message, plus message rate stats. Only arrival times are kept, for a window you choose (1 minute to 1 hour, default 5 minutes), so it uses very little memory.
- An opt-in value graph in the activity panel (a collapsible "Value graph" section at the bottom of the panel, shown only for topics whose latest payload is a number). When on, int/float payloads are recorded as (time, value) pairs, within the same history window and a fixed memory cap, and drawn as a line graph. Off by default; values are only recorded from the moment it is enabled.
- Integer, float, and string detection with value copy controls.
- Light and dark mode that follows the operating system (macOS, Windows, Linux) or can be forced, plus selectable themes.
- Text and hex payload views, with automatic reconnection after transient failures.

## Linux build dependencies

GPUI needs a C/C++ toolchain and some system development libraries.

Fedora:

```sh
sudo dnf install gcc gcc-c++ clang cmake pkgconf-pkg-config \
  freetype-devel fontconfig-devel libxcb-devel libxkbcommon-devel \
  libxkbcommon-x11-devel wayland-devel openssl-devel alsa-lib-devel \
  vulkan-loader-devel
```

Debian/Ubuntu:

```sh
sudo apt install build-essential clang cmake pkg-config \
  libfreetype-dev libfontconfig-dev libxcb1-dev libxkbcommon-dev \
  libxkbcommon-x11-dev libwayland-dev libssl-dev libasound2-dev \
  libvulkan-dev
```

The list may need adjusting for your GPUI version. If the build reports another missing library, install its `-devel`/`-dev` package.

## Run

With Rust and Cargo installed:

```sh
cargo run
```

The **+** in the tab bar shows your four most recently used connections that are not open yet, and a search box that reaches all of them. The bar shows as many tabs as fit; an arrow with a number lists the others. The menu (top left) > **Connections…** (or **Manage connections…** in the picker) opens the connection manager, which lists every saved connection (most recently used first) with edit, delete and add. A saved connection opens in its own tab and connects straight away; open several (up to 8 at a time) to watch multiple brokers side by side. Use **Disconnect**/**Connect** to control the selected tab, and the **×** on a tab to close it. TLS uses the system CA store; custom CA files and client certificates are not supported yet.

The client subscribes to `#` and `$SYS/#`. Topics appear as messages arrive, including retained messages sent by the broker. Messages are kept in memory, not saved to disk. Large payload previews and topic storage are bounded to limit memory use.

## Profiles

Profiles are stored in the OS configuration directory, normally
`~/.config/mqttoxide/profiles.json` on Linux (respecting `XDG_CONFIG_HOME`).

**Passwords are currently stored in plain text in this file.**

## Appearance and themes

Open the menu (top left), then **Theme**, to choose **Match system**, **Light** or **Dark**, and a theme for the current mode. The choice is saved in `settings.json` next to `profiles.json`.

Built-in themes: Default Light/Dark, Nord, Solarized Light and Solarized Dark. To add your own, put theme files in the `themes` folder of the configuration directory and restart. Files use the gpui-component theme format; `src/ui/themes/bundled.json` is a working example.

The interface size follows the operating system's display scaling automatically (macOS, Windows and Linux). Layout sizes use `rem` units, so text, buttons and menus scale together.

The configuration directory is `%APPDATA%\mqttoxide\config` on Windows, `~/Library/Application Support/mqttoxide` on macOS and `~/.config/mqttoxide` on Linux.

## Test data

`scripts/publish_test.py` publishes sample topics (numbers, JSON, binary, bursts for the arrival timeline, deep and many topics). With [uv](https://docs.astral.sh/uv/) installed, this starts a throwaway local broker and publishes to it; then add a connection to `localhost:1883` in the app:

```sh
uvx --with paho-mqtt --with amqtt python scripts/publish_test.py --serve
```

To publish to a broker that is already running:

```sh
uvx --with paho-mqtt python scripts/publish_test.py --host localhost
```

Use `--help` for the port, credentials, TLS, duration, topic count and `--bind`/`--broker-only` for the local broker.

## Development

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## AppImage

CI runs the unit tests and then builds a Linux x86_64 AppImage, for every pull request and push to `main`, or when started by hand. If a test fails, no AppImage or release is made. GitHub uses `.github/workflows/ci.yml`; Forgejo uses `.forgejo/workflows/ci.yml` and needs an x86_64 runner with the label `docker`. Download the file from the workflow run (Forgejo puts it in a zip), then:

```sh
chmod +x MqttOxide-*.AppImage
./MqttOxide-*.AppImage
```

It needs glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36) and a Vulkan driver. `packaging/linux/build-appimage.sh` builds the same file in `dist/`, but that one only runs on systems with the same glibc version as yours or newer.

### App menu and window icon

Add the AppImage to your app menu with [Gear Lever](https://flathub.org/apps/it.mijorus.gearlever). On Wayland, the window and taskbar icon come from that menu entry; without one, the desktop shows a standard icon.

### Releases

Set `version` in `Cargo.toml`, run `cargo build` so `Cargo.lock` follows, and commit both. The tag must be `v` plus that version, such as `v0.1.0`; otherwise the job stops.

- **Forgejo:** push the tag (`git tag v0.1.0 && git push origin v0.1.0`). The job creates the release and adds the AppImage.
- **GitHub:** publish a release with that tag. The job adds the AppImage to it.

## Changing limits and looks

These are fixed when the app is built, so rebuild after a change:

- `src/config.rs`: limits, timeouts and defaults, such as the number of open connections, history length and memory use.
- `src/ui/style.rs`: sizes, widths, borders and corner radii.
