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
    /// Program (and arguments) to run when the countdown is done
    pub done_command: Option<DoneCommand>,
    /// Play the sound even if the done command runs
    pub done_command_with_sound: bool,
}

/// Program with arguments. A reminder text is appended as last argument.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(try_from = "DoneCommandValue")]
pub struct DoneCommand {
    pub program: PathBuf,
    pub args: Vec<String>,
}

impl From<PathBuf> for DoneCommand {
    fn from(program: PathBuf) -> Self {
        Self {
            program,
            args: Vec::new(),
        }
    }
}

/// `"program"` or `["program", "arg", ...]`
#[derive(Deserialize)]
#[serde(untagged)]
enum DoneCommandValue {
    Program(PathBuf),
    WithArgs(Vec<String>),
}

impl TryFrom<DoneCommandValue> for DoneCommand {
    type Error = &'static str;

    fn try_from(value: DoneCommandValue) -> Result<Self, Self::Error> {
        match value {
            DoneCommandValue::Program(program) => Ok(program.into()),
            DoneCommandValue::WithArgs(mut parts) => {
                if parts.is_empty() {
                    return Err("`done_command` must not be empty");
                }
                let program = PathBuf::from(parts.remove(0));
                Ok(Self {
                    program,
                    args: parts,
                })
            }
        }
    }
}

impl Settings {
    /// Loads settings from `path`, which must exist
    pub fn load(path: &Path) -> Result<Self> {
        Self::read(path)?.ok_or_else(|| eyre!("{}: file not found", path.display()))
    }

    /// Loads settings from `path`. A missing file means default settings.
    pub fn load_or_default(path: &Path) -> Result<Self> {
        Ok(Self::read(path)?.unwrap_or_default())
    }

    fn read(path: &Path) -> Result<Option<Self>> {
        match fs::read_to_string(path) {
            Ok(content) => toml::from_str(&content)
                .map(Some)
                .map_err(|e| eyre!("{}: {e}", path.display())),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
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

    fn parse(s: &str) -> Result<Settings, toml::de::Error> {
        toml::from_str(s)
    }

    #[test]
    fn settings_parse() {
        let settings = parse(r#"done_command = "say""#).unwrap();
        assert_eq!(settings.done_command, Some(PathBuf::from("say").into()));
        assert!(!settings.done_command_with_sound);
        assert_eq!(parse("").unwrap(), Settings::default());
        assert!(parse("unknown = 1").is_err());
    }

    #[test]
    fn settings_parse_command_with_args() {
        let settings = parse(
            r#"
            done_command = ["say", "--repeat", "3"]
            done_command_with_sound = true
            "#,
        )
        .unwrap();
        assert_eq!(
            settings.done_command,
            Some(DoneCommand {
                program: PathBuf::from("say"),
                args: vec!["--repeat".into(), "3".into()],
            })
        );
        assert!(settings.done_command_with_sound);
        assert!(parse("done_command = []").is_err());
    }

    #[test]
    fn settings_missing_file() {
        let path = Path::new("missing/config.toml");
        assert_eq!(
            Settings::load_or_default(path).unwrap(),
            Settings::default()
        );
        assert!(Settings::load(path).is_err());
    }
}
