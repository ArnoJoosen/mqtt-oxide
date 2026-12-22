mod app;
mod config;
mod json;
mod model;
mod mqtt;
mod payload;
mod state;
mod storage;
mod topics;
mod ui;

fn main() -> anyhow::Result<()> {
    // Stop on invalid/unreadable settings rather than replacing saved profiles.
    let profiles = storage::load_profiles()?;
    app::run(profiles, storage::load_settings());
    Ok(())
}
