mod app;
mod json;
mod mqtt;
mod payload;
mod profiles;
mod storage;
mod topics;
mod ui;

fn main() -> anyhow::Result<()> {
    // Stop on invalid/unreadable settings rather than replacing saved profiles.
    let profiles = storage::load_profiles()?;
    app::run(profiles);
    Ok(())
}
