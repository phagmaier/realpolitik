use std::io::{self, Write};

use serde::{Deserialize, Serialize};

use super::World;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checkpoint {
    gold: u64,
    cities: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    golden_age_meter: Option<u64>,
    effects: u64,
    research: u64,
    civilians: u64,
    units: u64,
    exploration: u64,
    contacts: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    passage_rights: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    searched_ruins: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    census: Option<u64>,
    world_step: Option<u64>,
}

impl World {
    pub fn checkpoint(&self, world_step: bool) -> Checkpoint {
        let actor = &self.actors[self.seat];
        let empire = &actor.empire;
        Checkpoint {
            gold: fingerprint(&empire.gold),
            cities: fingerprint(&empire.cities),
            golden_age_meter: (!empire.meter.is_empty()).then(|| fingerprint(&empire.meter)),
            effects: fingerprint(&empire.effects),
            research: fingerprint(&empire.research),
            civilians: fingerprint(&empire.civilians),
            units: fingerprint(&actor.exploration.view.units),
            exploration: fingerprint(&actor.exploration),
            contacts: fingerprints(self.actors.iter().map(|a| &a.exploration.met)),
            passage_rights: (!self.rights.is_empty()).then(|| fingerprint(&self.rights)),
            searched_ruins: (!self.rules.searched_ruins.is_empty())
                .then(|| fingerprint(&self.rules.searched_ruins)),
            census: self.census.as_ref().map(fingerprint),
            world_step: world_step.then(|| fingerprint(&self.position())),
        }
    }
}

struct Checksum(u64);

impl Write for Checksum {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        for &byte in bytes {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub fn fingerprint(value: &impl Serialize) -> u64 {
    fingerprints(std::iter::once(value))
}

fn fingerprints(values: impl Iterator<Item = impl Serialize>) -> u64 {
    let mut hash = Checksum(0xcbf29ce484222325);
    for value in values {
        serde_json::to_writer(&mut hash, &value).expect("canonical simulation JSON");
    }
    hash.0
}
