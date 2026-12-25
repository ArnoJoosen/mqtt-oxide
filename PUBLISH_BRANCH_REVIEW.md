# Publishing branch — follow-up review

**Recommendation: approve the reviewed changes.** Both previous findings are resolved. No new blocking issue surfaced in the six files changed since the previous review.

Compared the current feature/pub-function source with develop (18c449f), including the latest fixes.

## Reconnect race — resolved

The [worker](src/mqtt/worker.rs#L126) now marks the connection as reconnecting before draining the client channel and discarding pending requests. The [publish path](src/mqtt/session.rs#L99) holds the same state lock until it hands off the request. A request accepted just before the state transition is discarded, and a request after it is refused. The timeout path uses the same ordering.

The [broker test](src/mqtt/tests.rs#L410) forces the timing window by holding the state lock while the broker disconnects. It queues a message before the worker can update the state, checks the failure, then verifies that the replacement connection receives only the explicitly retried message.

## Retained message warning — resolved

The [publish panel](src/ui/publish_panel.rs#L158) renders the previous result independently from the current draft warning. A failed publish can no longer hide the warning that an empty retained payload clears the stored message.

The [UI regression test](src/ui/e2e/publish.rs#L202) edits a retained draft while a QoS 1 acknowledgement is outstanding, disconnects and reconnects, and checks both notices. It also verifies the broker receives the intentional empty retained publish and the warning clears after confirmation.

## Linux verification

- `cargo test --locked --quiet` passed all 172 tests in 8.09 seconds, including both new regressions. None failed or were ignored.
- `cargo fmt --check` passed.
- `cargo clippy --locked --all-targets --quiet` passed.

Windows and macOS were not exercised in this review.
