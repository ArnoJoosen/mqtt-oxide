# MQTT Oxide

A fast desktop MQTT client for exploring topics and inspecting messages. Built with Rust and [GPUI](https://www.gpui.rs).

> Early development.

## Features

- **Topic tree** that fills in live as messages arrive
- **Message inspector** with collapsible JSON, raw text and hex views
- **Publishing** to any topic, with QoS and retain, and whether the broker confirmed it
- **Several brokers at once**, each in its own tab
- **Activity timeline** and a graph for numeric values
- **Light and dark themes** that follow your system, or your own

## Install

**Linux:** download the AppImage from [Releases](https://github.com/ArnoJoosen/mqtt-oxide/releases) and add it to your app menu with [Gear Lever](https://flathub.org/apps/it.mijorus.gearlever). Or run it directly:

```sh
chmod +x MqttOxide-*.AppImage
./MqttOxide-*.AppImage
```

It needs a Vulkan driver. Tested on Ubuntu 24.04 and Fedora 45.

**Windows:** download the `.exe` from [Releases](https://github.com/ArnoJoosen/mqtt-oxide/releases) and start it. Windows may warn about an unknown app: choose **More info**, then **Run anyway**.

**macOS:** download the `.dmg` from [Releases](https://github.com/ArnoJoosen/mqtt-oxide/releases) and drag the app to Applications. The first time, macOS blocks it: open **System Settings → Privacy & Security** and choose **Open Anyway**.

## Build from source

Install [Rust](https://rustup.rs), and on Linux also the [system libraries](CONTRIBUTING.md#linux-libraries). Then:

```sh
cargo run --release
```

## Good to know

- **Passwords are saved as plain text** in your settings folder.
- TLS uses the certificates of your system. Custom CA files and client certificates are not supported yet.
- Messages are kept in memory only and are gone when you close the app.

<details>
<summary>Settings folder and custom themes</summary>

| System | Folder |
|---|---|
| Linux | `~/.config/mqttoxide` |
| Windows | `%APPDATA%\mqttoxide\config` |
| macOS | `~/Library/Application Support/mqttoxide` |

To add a theme, put a [gpui-component](https://github.com/longbridge/gpui-kit) theme file in the `themes` folder inside it and restart the app. [`bundled.json`](src/ui/themes/bundled.json) is a working example.

</details>

## Contributing

Pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md).

## Built with

| Library | Used for | License |
|---|---|---|
| [GPUI](https://github.com/zed-industries/zed) | Window and drawing | Apache 2.0 |
| [gpui-component](https://github.com/longbridge/gpui-kit) | Buttons, inputs, themes and icons | Apache 2.0 |
| [rumqttc](https://github.com/bytebeamio/rumqtt) | MQTT connection | Apache 2.0 |
| [rustls](https://github.com/rustls/rustls) | TLS | Apache 2.0, ISC or MIT |
| [Tokio](https://github.com/tokio-rs/tokio) | Networking | MIT |

[`Cargo.toml`](Cargo.toml) lists the other libraries.

## License

MQTT Oxide is licensed under [MIT](LICENSE). The licenses of all libraries are in the app, under **Licenses** in the menu, and in [LICENSES.txt](packaging/licenses/LICENSES.txt).
