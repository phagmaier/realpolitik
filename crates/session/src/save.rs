use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::Path;

use rivals::Memory;
use serde::{Deserialize, Serialize};
use serde_json::value::{RawValue, to_raw_value};
use sim::{ActorId, Hex, Position, UnitId, World, WorldDefinition, fingerprint};

use crate::replay::Instructed;
use crate::{Journal, Notice, Record, Session, Standing, content, standing};

const FORMAT_VERSION: u32 = 12;
const RULES_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope<'a> {
    format_version: u32,
    rules_version: u32,
    content_id: u64,
    checksum: u64,
    #[serde(borrow)]
    payload: &'a RawValue,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Save<'a> {
    initial: Cow<'a, WorldDefinition>,
    position: Position<'a>,
    history: Cow<'a, [Record]>,
    notices: Cow<'a, [Notice]>,
    memories: Cow<'a, BTreeMap<ActorId, Memory>>,
    standing: Cow<'a, BTreeMap<UnitId, Standing>>,
    detours: Cow<'a, BTreeMap<UnitId, BTreeSet<Hex>>>,
    instructions: Cow<'a, [Instructed]>,
}

impl Session {
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if !self.human_turn() {
            return Err("can only save during the human turn".into());
        }
        let payload = to_raw_value(&Save {
            initial: Cow::Borrowed(&self.initial),
            position: self.world.position(),
            history: Cow::Borrowed(&self.history),
            notices: Cow::Borrowed(self.notices()),
            memories: Cow::Borrowed(&self.memories),
            standing: Cow::Borrowed(&self.standing),
            detours: Cow::Borrowed(&self.detours),
            instructions: Cow::Borrowed(&self.instructions),
        })
        .map_err(|e| e.to_string())?;
        let file = Envelope {
            format_version: FORMAT_VERSION,
            rules_version: RULES_VERSION,
            content_id: self.content_id,
            checksum: fingerprint(&payload),
            payload: &payload,
        };
        replace_file(path, &file).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn load(path: &Path, rules: &str) -> Result<Self, String> {
        let data = fs::read(path).map_err(|e| e.to_string())?;
        let damaged = |e| format!("damaged save: {e}");
        let file: Envelope = serde_json::from_slice(&data).map_err(damaged)?;
        if file.format_version != FORMAT_VERSION {
            return Err(format!(
                "incompatible save format version {}",
                file.format_version
            ));
        }
        if file.rules_version != RULES_VERSION {
            return Err(format!("incompatible rules version {}", file.rules_version));
        }
        if file.content_id != fingerprint(&rules) {
            return Err("incompatible rules content".into());
        }
        if file.checksum != fingerprint(&file.payload) {
            return Err("damaged save: checksum mismatch".into());
        }
        let save: Save = serde_json::from_str(file.payload.get()).map_err(damaged)?;
        let world = World::restore(&save.initial, content(rules)?, save.position)?;
        if world.seat() != 0 {
            return Err("save is not at a human decision".into());
        }
        let computers: BTreeSet<_> = save.initial.computer_seats().collect();
        if !computers.iter().eq(save.memories.keys()) {
            return Err("saved rival memories do not match the computer seats".into());
        }
        standing::validate(&save.standing, world.map())?;
        let mut given = save.instructions.iter().map(|given| given.after_orders);
        if !given.clone().is_sorted() || given.any(|after| after > save.history.len()) {
            return Err("saved instructions do not fit the order history".into());
        }
        Ok(Self {
            initial: save.initial.into_owned(),
            content_id: file.content_id,
            journal: Journal::restore(&world, save.notices.into_owned())?,
            world,
            history: save.history.into_owned(),
            memories: save.memories.into_owned(),
            standing: save.standing.into_owned(),
            detours: save.detours.into_owned(),
            instructions: save.instructions.into_owned(),
            autosave: None,
            trace: None,
        })
    }

    pub fn restore(&mut self, path: &Path, rules: &str) -> Result<(), String> {
        if !self.human_turn() {
            return Err("can only load during the human turn".into());
        }
        let mut next = Self::load(path, rules)?;
        next.trace = self.trace.take().map(|_| Vec::new());
        *self = next;
        Ok(())
    }
}

pub fn replace_file(path: &Path, content: &impl Serialize) -> io::Result<()> {
    replace(path, content, File::sync_all)
}

fn replace(
    path: &Path,
    content: &impl Serialize,
    sync_folder: impl FnOnce(&File) -> io::Result<()>,
) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let directory = File::open(parent)?;
    let mut name = path
        .file_name()
        .ok_or(io::ErrorKind::InvalidInput)?
        .to_owned();
    name.push(format!(".{}.tmp", std::process::id()));
    let temp = parent.join(name);
    let mut file = BufWriter::new(File::create(&temp)?);
    let mut write = || -> io::Result<()> {
        serde_json::to_writer(&mut file, content)?;
        file.flush()?;
        file.get_ref().sync_all()?;
        fs::rename(&temp, path)
    };
    if let Err(e) = write() {
        let _ = fs::remove_file(&temp);
        return Err(e);
    }
    let _ = sync_folder(&directory);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_already_in_place_counts_even_if_the_folder_cannot_be_synced() {
        let folder = std::env::temp_dir().join(format!("realpolitik-save-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        let path = folder.join("game.json");
        let written = |payload: &str, sync_folder: fn(&File) -> io::Result<()>| {
            let payload = RawValue::from_string(payload.into()).unwrap();
            let envelope = Envelope {
                format_version: FORMAT_VERSION,
                rules_version: RULES_VERSION,
                content_id: 0,
                checksum: 0,
                payload: &payload,
            };
            replace(&path, &envelope, sync_folder).unwrap();
            fs::read_to_string(&path).unwrap()
        };
        assert!(written("1", File::sync_all).contains("\"payload\":1"));
        assert!(written("2", |_| Err(io::ErrorKind::Other.into())).contains("\"payload\":2"));
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_file(&path).unwrap();
        fs::remove_dir(&folder).unwrap();
    }
}
