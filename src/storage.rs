use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use directories::ProjectDirs;
use tempfile::NamedTempFile;

use serde::Serialize;

use crate::model::{ProfileCollection, Settings};

/// Per-user configuration directory (`%APPDATA%` on Windows, `~/Library/Application Support`
/// on macOS, `$XDG_CONFIG_HOME` on Linux).
fn system_config_dir() -> Result<PathBuf> {
    let dirs = ProjectDirs::from("", "", "mqttoxide")
        .context("Could not locate the configuration directory")?;
    Ok(dirs.config_dir().to_path_buf())
}

#[cfg(not(test))]
fn config_dir() -> Result<PathBuf> {
    system_config_dir()
}

/// Tests never touch the real settings: every test runs on its own thread and gets its own
/// empty folder, which is removed when the test ends.
#[cfg(test)]
#[expect(clippy::unnecessary_wraps, reason = "the same signature as in the app")]
fn config_dir() -> Result<PathBuf> {
    thread_local! {
        static DIRECTORY: tempfile::TempDir =
            tempfile::tempdir().expect("could not create a settings folder for the test");
    }
    Ok(DIRECTORY.with(|directory| directory.path().join("mqttoxide")))
}

/// Makes every later save of this test fail: a file takes the place of the folder.
#[cfg(test)]
pub fn make_unwritable() {
    let directory = config_dir().unwrap();
    fs::remove_dir_all(&directory).ok();
    fs::write(directory, "").unwrap();
}

/// Makes saving one file fail in this test, or work again: a folder takes the place of the file.
#[cfg(test)]
pub fn block_file(name: &str, blocked: bool) {
    let path = config_dir().unwrap().join(name);
    if blocked {
        fs::remove_file(&path).ok();
        fs::create_dir_all(path).unwrap();
    } else {
        fs::remove_dir(path).unwrap();
    }
}

/// Folder where users can drop extra theme files.
pub fn themes_dir() -> Result<PathBuf> {
    Ok(config_dir()?.join("themes"))
}

fn profiles_path() -> Result<PathBuf> {
    Ok(config_dir()?.join("profiles.json"))
}

fn settings_path() -> Result<PathBuf> {
    Ok(config_dir()?.join("settings.json"))
}

/// Loads UI settings. A missing or unreadable file gives the defaults, because settings
/// are not worth refusing to start for; the file is only replaced on the next save.
pub fn load_settings() -> Settings {
    settings_path()
        .and_then(|path| load_settings_from(&path))
        .unwrap_or_default()
}

fn load_settings_from(path: &Path) -> Result<Settings> {
    match fs::read(path) {
        Ok(contents) => serde_json::from_slice(&contents)
            .with_context(|| format!("Invalid settings file: {}", path.display())),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Settings::default()),
        Err(error) => Err(error).with_context(|| format!("Could not read {}", path.display())),
    }
}

pub fn save_settings(settings: &Settings) -> Result<()> {
    write_json_atomic(&settings_path()?, settings)
}

pub fn load_profiles() -> Result<ProfileCollection> {
    load_from(&profiles_path()?)
}

fn load_from(path: &Path) -> Result<ProfileCollection> {
    let contents = match fs::read(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Ok(ProfileCollection::default());
        }
        Err(error) => {
            return Err(error).with_context(|| format!("Could not read {}", path.display()));
        }
    };
    let collection: ProfileCollection = serde_json::from_slice(&contents)
        .with_context(|| format!("Invalid profile file: {}", path.display()))?;
    collection
        .validate()
        .with_context(|| format!("Invalid profile file: {}", path.display()))?;
    Ok(collection)
}

pub fn save_profiles(collection: &ProfileCollection) -> Result<()> {
    save_to(&profiles_path()?, collection)
}

fn save_to(path: &Path, collection: &ProfileCollection) -> Result<()> {
    collection.validate()?;
    write_json_atomic(path, collection)
}

/// Writes through a temporary file and replaces the target, so a crash never leaves
/// a half-written file behind.
fn write_json_atomic(path: &Path, value: &impl Serialize) -> Result<()> {
    let directory = path.parent().context("Invalid configuration path")?;
    fs::create_dir_all(directory).context("Could not create the configuration directory")?;
    let mut temporary = NamedTempFile::new_in(directory)?;
    serde_json::to_writer_pretty(&mut temporary, value)?;
    temporary.write_all(b"\n")?;
    temporary.as_file().sync_all()?;
    temporary
        .persist(path)
        .with_context(|| format!("Could not save {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::{self, Random};

    /// A damaged file gives an error or something that can be used and saved, never a crash.
    #[test]
    fn random_damage_to_the_saved_files_is_no_crash() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("file.json");
        for seed in random::seeds(300) {
            let mut random = Random::new(seed);
            for good in [
                include_bytes!("../packaging/smoke-test/profiles.json").as_slice(),
                include_bytes!("../packaging/smoke-test/settings.json"),
            ] {
                let mut contents = good.to_vec();
                random.damage(&mut contents);
                fs::write(&path, contents).unwrap();
                if let Ok(settings) = load_settings_from(&path) {
                    assert!(settings.activity_window_ms() > 0);
                }
                if let Ok(profiles) = load_from(&path) {
                    // Without `save_to`, which waits for the disk.
                    let saved = serde_json::to_vec(&profiles).unwrap();
                    fs::write(&path, saved).unwrap();
                    assert_eq!(
                        load_from(&path).unwrap().profiles.len(),
                        profiles.profiles.len()
                    );
                }
            }
        }
    }
    use crate::model::ConnectionProfile;

    /// An update must never lose the connections of the user.
    #[test]
    fn files_of_version_0_1_0_still_load() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("packaging/smoke-test");
        let collection = load_from(&folder.join("profiles.json")).unwrap();
        let profile = &collection.profiles[0];
        assert_eq!(collection.profiles.len(), 1);
        assert_eq!(collection.selected_profile_id, Some(profile.id));
        assert_eq!((profile.name.as_str(), profile.port), ("Home", 18830));
        assert_eq!(profile.host, "127.0.0.1");
        assert_eq!(profile.username, "tester");
        assert_eq!(profile.password, "test-only");
        assert!(!profile.use_tls);

        let settings = load_settings_from(&folder.join("settings.json")).unwrap();
        assert_eq!(settings.appearance, crate::model::Appearance::Dark);
        assert_eq!(settings.recent_profiles, [profile.id]);
        assert_eq!(settings.activity_window_minutes, Some(15));
        assert!(settings.show_activity && settings.plot_values);
    }

    #[test]
    fn profile_and_selection_survive_restart_and_edits() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("profiles.json");
        let profile = ConnectionProfile {
            name: "Home".into(),
            username: "arno".into(),
            password: "test-only-password".into(),
            ..Default::default()
        };
        let id = profile.id;
        let mut collection = ProfileCollection {
            profiles: vec![profile],
            selected_profile_id: Some(id),
            ..Default::default()
        };
        save_to(&path, &collection)?;
        let loaded = load_from(&path)?;
        assert_eq!(loaded.selected_profile_id, Some(id));
        assert_eq!(loaded.profiles[0].password, "test-only-password");
        collection.profiles[0].name = "Home edited".into();
        save_to(&path, &collection)?;
        let loaded = load_from(&path)?;
        assert_eq!(loaded.profiles.len(), 1);
        assert_eq!(loaded.profiles[0].name, "Home edited");
        assert_eq!(loaded.profiles[0].id, id);
        Ok(())
    }

    #[test]
    fn settings_round_trip_and_bad_files_fall_back_to_defaults() -> Result<()> {
        use crate::model::Appearance;
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("settings.json");
        assert_eq!(load_settings_from(&path)?.appearance, Appearance::System);
        let settings = Settings {
            appearance: Appearance::Dark,
            dark_theme: Some("Nord".into()),
            ..Default::default()
        };
        write_json_atomic(&path, &settings)?;
        let loaded = load_settings_from(&path)?;
        assert_eq!(loaded.appearance, Appearance::Dark);
        assert_eq!(loaded.dark_theme.as_deref(), Some("Nord"));
        fs::write(&path, "{broken")?;
        assert!(load_settings_from(&path).is_err());
        Ok(())
    }

    #[test]
    fn missing_file_is_empty_but_invalid_files_are_errors() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("profiles.json");
        assert!(load_from(&path)?.profiles.is_empty());
        for content in ["{broken json", r#"{"version":99,"profiles":[]}"#] {
            fs::write(&path, content)?;
            assert!(load_from(&path).is_err());
            assert_eq!(fs::read_to_string(&path)?, content);
        }
        Ok(())
    }

    #[test]
    fn older_profiles_without_optional_fields_still_load() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("profiles.json");
        fs::write(
            &path,
            r#"{"version":1,"profiles":[{
            "id":"e7d1145c-527d-4c15-8701-f6a1a8734c10",
            "name":"Old profile","host":"localhost","port":1883,"use_tls":false
        }]}"#,
        )?;
        let loaded = load_from(&path)?;
        assert_eq!(loaded.profiles[0].username, "");
        assert_eq!(loaded.profiles[0].password, "");
        assert!(loaded.selected_profile_id.is_none());
        Ok(())
    }

    #[test]
    fn deleting_profiles_persists_and_clears_only_the_deleted_selection() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("profiles.json");
        let first = ConnectionProfile {
            name: "First".into(),
            ..Default::default()
        };
        let second = ConnectionProfile {
            name: "Second".into(),
            ..Default::default()
        };
        let first_id = first.id;
        let second_id = second.id;
        let mut collection = ProfileCollection {
            profiles: vec![first, second],
            selected_profile_id: Some(first_id),
            ..Default::default()
        };
        save_to(&path, &collection)?;

        assert!(collection.remove_profile(second_id));
        save_to(&path, &collection)?;
        let mut loaded = load_from(&path)?;
        assert_eq!(loaded.profiles.len(), 1);
        assert_eq!(loaded.selected_profile_id, Some(first_id));

        assert!(loaded.remove_profile(first_id));
        save_to(&path, &loaded)?;
        let mut empty = load_from(&path)?;
        assert!(empty.profiles.is_empty());
        assert!(empty.selected_profile_id.is_none());
        assert!(!empty.remove_profile(first_id));
        Ok(())
    }

    #[test]
    fn invalid_save_preserves_previous_file() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("profiles.json");
        save_to(&path, &ProfileCollection::default())?;
        let before = fs::read(&path)?;
        let invalid = ProfileCollection {
            profiles: vec![ConnectionProfile::default()],
            ..Default::default()
        };
        assert!(save_to(&path, &invalid).is_err());
        assert_eq!(fs::read(&path)?, before);
        Ok(())
    }

    #[test]
    fn tests_do_not_use_the_real_settings() -> Result<()> {
        let real = system_config_dir()?;
        for path in [profiles_path()?, settings_path()?, themes_dir()?] {
            assert!(!path.starts_with(&real), "{}", path.display());
        }
        save_settings(&Settings {
            show_activity: true,
            ..Settings::default()
        })?;
        assert!(load_settings().show_activity);
        // Another test, on another thread, starts empty.
        let other = std::thread::spawn(|| load_settings().show_activity);
        assert!(!other.join().unwrap());
        Ok(())
    }
}
