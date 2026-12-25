// Without this, Windows opens a console next to the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod json;
mod model;
mod mqtt;
mod payload;
#[cfg(test)]
mod random;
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
