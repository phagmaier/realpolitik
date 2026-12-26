use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::saves;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Speed {
    #[default]
    Normal,
    Short,
    Off,
}

impl Speed {
    fn normal(&self) -> bool {
        *self == Self::Normal
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Choices {
    pub(crate) move_on: bool,
    #[serde(skip_serializing_if = "Speed::normal")]
    pub(crate) motion: Speed,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            move_on: true,
            motion: Speed::Normal,
        }
    }
}

#[derive(Debug)]
pub struct Settings {
    choices: Choices,
    path: Option<PathBuf>,
    problem: Option<String>,
}

impl Settings {
    pub fn in_home() -> Self {
        match saves::data_folder() {
            Some(folder) => Self::in_file(&folder.join("settings.json")),
            None => Self {
                choices: Choices::default(),
                path: None,
                problem: Some("Set HOME or XDG_DATA_HOME to keep settings.".into()),
            },
        }
    }

    pub fn in_file(path: &Path) -> Self {
        let read = match fs::read(path) {
            Ok(text) => serde_json::from_slice(&text).map_err(|e| e.to_string()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Choices::default()),
            Err(e) => Err(e.to_string()),
        };
        let problem = read.as_ref().err().map(|problem| {
            let path = path.display();
            format!("Your settings could not be read, so the usual ones apply. {path}: {problem}")
        });
        Self {
            choices: read.unwrap_or_default(),
            path: Some(path.to_owned()),
            problem,
        }
    }

    pub(crate) fn choices(&self) -> Choices {
        self.choices
    }

    pub(crate) fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    pub(crate) fn choose(&mut self, choices: Choices) {
        self.choices = choices;
        if let Some(path) = &self.path {
            let kept = session::replace_file(path, &choices);
            self.problem = kept.err().map(|problem| {
                let path = path.display();
                format!("This lasts until you close the game. {path}: {problem}")
            });
        }
    }
}
