use crate::constants::APP_NAME;
use color_eyre::eyre::{Result, eyre};
use directories::ProjectDirs;
use serde::Deserialize;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

pub struct Config {
    pub log_dir: PathBuf,
    pub data_dir: PathBuf,
    pub config_file: PathBuf,
}

/// User settings of `config.toml`
#[derive(Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// Program to run when the countdown is done
    pub done_command: Option<PathBuf>,
}

impl Settings {
    /// Loads settings from `path`. A missing file means default settings.
    pub fn load(path: &Path) -> Result<Self> {
        match fs::read_to_string(path) {
            Ok(content) => toml::from_str(&content).map_err(|e| eyre!("{}: {e}", path.display())),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(eyre!("{}: {e}", path.display())),
        }
    }
}

impl Config {
    pub fn init() -> Result<Self> {
        // default logs dir
        let log_dir = get_default_state_dir()?.join("logs");
        fs::create_dir_all(&log_dir)?;

        // default data dir
        let data_dir = get_default_state_dir()?.join("data");
        fs::create_dir_all(&data_dir)?;

        let config_file = get_project_dir()?.config_dir().join("config.toml");

        Ok(Self {
            log_dir,
            data_dir,
            config_file,
        })
    }
}

pub fn get_project_dir() -> Result<ProjectDirs> {
    let dirs = ProjectDirs::from("", "", APP_NAME)
        .ok_or_else(|| eyre!("Failed to get project directories"))?;

    Ok(dirs)
}

fn get_default_state_dir() -> Result<PathBuf> {
    let dirs = get_project_dir()?;
    let directory: PathBuf = dirs
        .state_dir()
        .unwrap_or_else(|| dirs.data_local_dir())
        .to_path_buf();

    Ok(directory)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_parse() {
        let settings: Settings = toml::from_str(r#"done_command = "timr-say""#).unwrap();
        assert_eq!(settings.done_command, Some(PathBuf::from("timr-say")));
        assert_eq!(toml::from_str::<Settings>("").unwrap(), Settings::default());
        assert!(toml::from_str::<Settings>("unknown = 1").is_err());
    }

    #[test]
    fn settings_missing_file() {
        let settings = Settings::load(Path::new("missing/config.toml")).unwrap();
        assert_eq!(settings, Settings::default());
    }
}
