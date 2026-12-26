use sim::{CityView, Hex};

use crate::desk::View;

pub(crate) struct Move {
    pub(crate) from: Hex,
    pub(crate) to: Hex,
}

pub(crate) struct Change {
    pub(crate) releases: bool,
    pub(crate) moves: Option<Move>,
    pub(crate) after: CityView,
}

impl Change {
    pub(crate) fn at(tile: Hex, city: &CityView, view: &View) -> Option<Self> {
        let releases = city.locked_tiles.contains(&tile);
        let after = if releases {
            view.observation.preview_release(&view.book, city, tile)
        } else {
            view.observation.preview_lock(&view.book, city, tile)
        };
        let after = after.ok()?;
        let only_in = |these: &[Hex], those: &[Hex]| {
            let mut these = these.iter().copied();
            these.find(|tile| !those.contains(tile))
        };
        let from = only_in(&city.worked_tiles, &after.worked_tiles);
        let to = only_in(&after.worked_tiles, &city.worked_tiles);
        Some(Self {
            releases,
            moves: from.zip(to).map(|(from, to)| Move { from, to }),
            after,
        })
    }
}
