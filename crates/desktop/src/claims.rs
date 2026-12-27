use std::collections::BTreeSet;

use sim::{ActorId, Hex, MapView};

use crate::camera::{SIDES, neighbor};
use crate::desk::View;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Owner {
    Nobody,
    Player,
    Rival(ActorId),
}

pub(crate) struct Claims<'a> {
    map: &'a MapView,
    own_land: BTreeSet<Hex>,
}

impl<'a> Claims<'a> {
    pub(crate) fn known_to(view: &'a View) -> Self {
        let observation = &view.observation;
        let cities = observation.cities.iter();
        Self {
            map: &observation.map,
            own_land: cities.flat_map(|city| city.territory.clone()).collect(),
        }
    }

    pub(crate) fn owner(&self, hex: Hex) -> Owner {
        let seen = self.map.tiles.get(&hex);
        match seen.and_then(|seen| seen.foreign_owner) {
            _ if self.own_land.contains(&hex) => Owner::Player,
            Some(rival) => Owner::Rival(rival),
            None => Owner::Nobody,
        }
    }

    pub(crate) fn outer_sides(
        &self,
        hex: Hex,
        owner: Owner,
    ) -> impl Iterator<Item = usize> + use<'_> {
        (0..SIDES).filter(move |&side| {
            let beyond = neighbor(hex, side, self.map.size);
            beyond.is_none_or(|at| self.owner(at) != owner)
        })
    }
}
