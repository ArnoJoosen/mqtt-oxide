# MqttOxide

A desktop MQTT client built with Rust, GPUI, and gpui-component for exploring topics and inspecting messages.

Early development. Message contents are not kept as a history yet.

## Features

- Saved connection profiles with username/password authentication and optional TLS, each opening in its own tab and shown with a generated GitHub-style avatar.
- Live topic tree with resizable panels; `$SYS` topics start collapsed.
- Message inspector with payload size, QoS, retained status, and message counts.
- Publishing: the send icon in the inspector header splits the inspector and opens a form for any topic, new or existing, with QoS and retain. Hover over a topic in the tree and click its send icon to publish to it. Ctrl+Enter (Cmd+Enter on macOS) sends; the form stays open and shows whether the message was sent (QoS 0) or confirmed by the broker (QoS 1 and 2).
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

## Changing limits and looks

These are fixed when the app is built, so rebuild after a change:

- `src/config.rs`: limits, timeouts and defaults, such as the number of open connections, history length and memory use.
- `src/ui/style.rs`: sizes, widths, borders and corner radii.
