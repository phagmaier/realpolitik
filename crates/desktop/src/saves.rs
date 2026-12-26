use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::wording;

const AUTOSAVES: u32 = 10;
const AUTOSAVE: &str = "autosave";
const QUICK: &str = "quicksave";
const EXTENSION: &str = "json";

#[derive(Clone, Debug)]
pub(crate) struct SavedGame {
    pub(crate) name: String,
    pub(crate) path: PathBuf,
    modified: SystemTime,
}

impl SavedGame {
    pub(crate) fn age(&self) -> String {
        let minutes = self.modified.elapsed().map_or(0, |age| age.as_secs() / 60);
        let ago = |count: u64, unit: &str| {
            let plural = if count == 1 { "" } else { "s" };
            format!("{count} {unit}{plural} ago")
        };
        match minutes {
            0 => "just now".into(),
            1..60 => ago(minutes, "minute"),
            60..1440 => ago(minutes / 60, "hour"),
            _ => ago(minutes / 1440, "day"),
        }
    }
}

#[derive(Debug)]
pub struct Saves {
    folder: Result<PathBuf, String>,
    games: Vec<SavedGame>,
}

pub(crate) fn data_folder() -> Option<PathBuf> {
    let absolute = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    let data = absolute("XDG_DATA_HOME")
        .or_else(|| absolute("HOME").map(|home| home.join(".local/share")));
    data.map(|data| data.join("realpolitik"))
}

impl Saves {
    pub fn in_home() -> Self {
        match data_folder() {
            Some(folder) => Self::in_folder(&folder.join("saves")),
            None => Self {
                folder: Err("Set HOME or XDG_DATA_HOME to save games.".into()),
                games: Vec::new(),
            },
        }
    }

    pub fn in_folder(folder: &Path) -> Self {
        let folder = fs::create_dir_all(folder)
            .map(|()| folder.to_owned())
            .map_err(|e| format!("Cannot use {}: {e}", folder.display()));
        let mut saves = Self {
            folder,
            games: Vec::new(),
        };
        saves.refresh();
        saves
    }

    pub(crate) fn problem(&self) -> Option<&str> {
        self.folder.as_ref().err().map(String::as_str)
    }

    pub(crate) fn games(&self) -> &[SavedGame] {
        &self.games
    }

    pub(crate) fn refresh(&mut self) {
        self.games.clear();
        let Ok(folder) = &self.folder else { return };
        let Ok(entries) = fs::read_dir(folder) else {
            return;
        };
        self.games.extend(entries.flatten().filter_map(|entry| {
            let path = entry.path();
            let modified = entry.metadata().and_then(|data| data.modified()).ok()?;
            let name = path.file_stem()?.to_str()?.to_owned();
            (path.extension()? == EXTENSION).then_some(SavedGame {
                name,
                path,
                modified,
            })
        }));
        self.games.sort_by(|a, b| {
            b.modified
                .cmp(&a.modified)
                .then_with(|| a.name.cmp(&b.name))
        });
    }

    fn path(&self, name: &str) -> Option<PathBuf> {
        let folder = self.folder.as_ref().ok()?;
        Some(folder.join(format!("{name}.{EXTENSION}")))
    }

    pub(crate) fn quick(&self) -> Option<PathBuf> {
        self.path(QUICK)
    }

    pub(crate) fn folder(&self) -> Option<PathBuf> {
        self.folder.as_ref().ok().cloned()
    }

    pub(crate) fn named(&self, name: &str) -> Result<PathBuf, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Name the save first.".into());
        }
        let allowed = |letter: char| letter.is_alphanumeric() || " -_".contains(letter);
        if !name.chars().all(allowed) || name.chars().count() > 40 {
            return Err("Use up to 40 letters, numbers, spaces, - or _.".into());
        }
        let lowercase = name.to_lowercase();
        if lowercase.starts_with(AUTOSAVE) || lowercase == QUICK {
            return Err("The game uses that name for its own saves.".into());
        }
        self.path(name)
            .ok_or_else(|| self.problem().unwrap_or_default().into())
    }

    pub(crate) fn exists(&self, path: &Path) -> bool {
        self.games.iter().any(|game| game.path == path)
    }
}

pub(crate) struct AutosaveSlot {
    pub(crate) path: PathBuf,
    _lock: File,
}

fn last_saved(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|data| data.modified()).ok()
}

pub(crate) fn claim_autosave(folder: &Path, loaded: Option<&Path>) -> Result<AutosaveSlot, String> {
    let paths = (1..=AUTOSAVES).map(|n| folder.join(format!("{AUTOSAVE} {n}.{EXTENSION}")));
    let mut slots: Vec<_> = paths
        .filter(|path| Some(path.as_path()) != loaded)
        .map(|path| (last_saved(&path), path))
        .collect();
    slots.sort_by_key(|(saved, _)| *saved);
    for (saved, path) in slots {
        let guard = path.with_extension("lock");
        let lock = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&guard)
            .map_err(|e| format!("{}: {e}", guard.display()))?;
        let in_use = matches!(lock.try_lock(), Err(TryLockError::WouldBlock));
        if !in_use && last_saved(&path) == saved {
            return Ok(AutosaveSlot { path, _lock: lock });
        }
    }
    Err("Every autosave is in use by another window.".into())
}

pub(crate) fn label(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or(path.as_os_str());
    wording::capitalized(&stem.to_string_lossy())
}
