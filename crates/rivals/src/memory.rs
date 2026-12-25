use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sim::{CITY_SPACING, Hex, Observation, UnitId, UnitKind};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Memory {
    pub(crate) errands: BTreeMap<UnitId, Hex>,
    pub(crate) barred_sites: BTreeSet<Hex>,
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
