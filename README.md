# MqttOxide

A desktop MQTT client built with Rust, GPUI, and gpui-component for exploring topics and inspecting messages.

Early development. Publishing and message history are not implemented yet.

## Features

- Saved connection profiles with username/password authentication and optional TLS.
- Live topic tree with resizable panels; `$SYS` topics start collapsed.
- Message inspector with payload size, QoS, retained status, and message counts.
- Collapsible JSON objects and arrays, a raw view, and copy controls for payloads and individual values.
- Integer, float, and string detection with value copy controls.
- Text and hex payload views, with automatic reconnection after transient failures.

## Run

With Rust and Cargo installed:

```sh
cargo run
```

Add a connection profile, save it, and click **Connect**. TLS uses the system CA store; custom CA files and client certificates are not supported yet.

The client subscribes to `#` and `$SYS/#`. Topics appear as messages arrive, including retained messages sent by the broker. Messages are kept in memory, not saved to disk. Large payload previews and topic storage are bounded to limit memory use.

## Profiles

Profiles are stored in the OS configuration directory, normally
`~/.config/mqttoxide/profiles.json` on Linux (respecting `XDG_CONFIG_HOME`).

**Passwords are currently stored in plain text in this file.**

## Development

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```
