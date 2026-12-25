//! Application state that does not depend on GPUI, so it can be tested without a window.

mod connection;
mod explorer;
mod inspector;
mod tabs;
mod workspace;

pub use connection::ConnectionController;
pub use explorer::ExplorerState;
pub use inspector::InspectorState;
pub use tabs::{Opened, Tab, Tabs};
pub use workspace::Workspace;
