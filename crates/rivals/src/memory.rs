use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sim::{CITY_SPACING, Hex, Journeys, MapView, Observation, Unit, UnitId, UnitKind};

const BLOCKER_REMEMBERED: u32 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Blocker {
    at: Hex,
    seen: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Memory {
    pub(crate) errands: BTreeMap<UnitId, Hex>,
    pub(crate) barred_sites: BTreeSet<Hex>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    blockers: Vec<Blocker>,
}

impl Memory {
    pub(crate) fn update(&mut self, observation: &Observation) {
        let map = &observation.map;
        self.errands
            .retain(|id, _| map.units.iter().any(|unit| unit.id == *id));
        self.barred_sites
            .extend(map.blocked_sites.iter().copied().filter(|site| {
                let mut cities = observation.cities.iter();
                cities.all(|city| city.at.distance(*site) >= CITY_SPACING)
            }));
        let round = observation.round;
        self.blockers.retain(|blocker| {
            !map.visible.contains(&blocker.at) && round - blocker.seen < BLOCKER_REMEMBERED
        });
        let in_sight = map.contacts.iter().map(|other| Blocker {
            at: other.at,
            seen: round,
        });
        self.blockers.extend(in_sight);
    }

    pub(crate) fn journeys(&self, map: &MapView, unit: Unit) -> Journeys {
        let blocked = self.blockers.iter().map(|blocker| blocker.at);
        map.journeys_avoiding(unit, &blocked.collect())
    }

    pub(crate) fn errands(
        &self,
        observation: &Observation,
        kind: UnitKind,
        except: Option<UnitId>,
    ) -> BTreeSet<Hex> {
        observation
            .map
            .units
            .iter()
            .filter(|unit| unit.kind == kind && Some(unit.id) != except)
            .filter_map(|unit| self.errands.get(&unit.id).copied())
            .collect()
    }
}
