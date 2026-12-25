# MQTT Oxide — Architecture and test review

**No blocking defects found in the changes reviewed.** The last reported issue, stale or incorrectly cleared save warnings, is fixed. I recommend keeping the current module boundaries and prioritizing feature work.

## Save failure recovery

[Preferences](src/ui/preferences.rs#L12) now update a dedicated settings error after every save attempt. [Profile operations](src/ui/profiles.rs) manage their own error. The [root view](src/ui/mod.rs#L229) can display both warnings at once.

The [new regression test](src/ui/e2e/preferences.rs#L84) independently blocks each file in isolated test storage. It verifies that saving a profile leaves a settings warning visible, that both warnings can coexist, and that each clears when its file is saved successfully. It also reloads the settings to confirm that the earlier theme choice survived the failed write.

## Architecture assessment

- [Tab state](src/state/tabs.rs) owns selection, limits and duplicate prevention. [UI connection handlers](src/ui/connection.rs) coordinate GPUI polling tasks.
- Each [workspace](src/state/workspace.rs) owns its connection, explorer and inspector. [MQTT](src/mqtt/mod.rs) exposes a session interface and keeps broker processing internal.
- [Topic tree operations](src/topics/tree.rs) and [history retention](src/topics/history.rs) have separate modules. Keep budget accounting with retention policy.
- [Connection tests](src/ui/e2e/connections.rs) cover tab deletion, rapid reconnects and simultaneous broker traffic. [Message tests](src/ui/e2e/messages.rs) cover expiration of the last visible arrival.

## Verification

| Linux check | Result |
|---|---|
| `cargo test --locked --quiet` | 146 passed, 0 failed, 0 ignored in 6.77 seconds |
| `cargo fmt --check` | Passed |
| `cargo clippy --locked --all-targets --quiet` | Passed |

The test brokers used local loopback sockets. Windows and macOS were not tested in this review.

## Optional performance measurements

- Measure redraw frequency while inactive tabs receive traffic. The polling handler currently requests a redraw for any changed workspace. Preserve visible status updates and fresh data on tab switches if optimizing.
- Measure UI latency during [synchronous file saves](src/storage.rs#L133) on slow storage. If moving writes to a background task, preserve ordering, error recovery and pending changes at shutdown.

Neither performance concern was demonstrated by this run.
