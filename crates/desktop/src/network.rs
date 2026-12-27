use std::collections::BTreeSet;

use sim::{
    ActorId, CityId, CityView, Connection, Hex, KnownLink, LinkChange, LinkId, Place, Quantity,
    RoadCondition, RoadWay, Situation,
};

use crate::desk::View;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinkState {
    InUse,
    Open,
    Closed,
    Damaged,
}

pub(crate) struct Stretch {
    pub(crate) known: KnownLink,
    pub(crate) next: Option<Hex>,
    pub(crate) users: Vec<CityId>,
    pub(crate) change: LinkChange,
    pub(crate) after: Vec<CityView>,
}

pub(crate) enum WayToJoin {
    Road {
        way: RoadWay,
        uncertain: bool,
        needs_passage: BTreeSet<ActorId>,
    },
    Needs(String),
    Unknown,
}

impl LinkState {
    pub(crate) fn of(known: &KnownLink, used: &BTreeSet<LinkId>) -> Self {
        if used.contains(&known.link.id) {
            Self::InUse
        } else if known.link.condition == RoadCondition::Damaged {
            Self::Damaged
        } else if known.permitted {
            Self::Open
        } else {
            Self::Closed
        }
    }
}

pub(crate) fn is_cut_off(view: &View, city: &CityView) -> bool {
    let mut obstacles = city.connection.obstacles(&view.observation.links);
    obstacles.next().is_some()
}

pub(crate) fn state(view: &View, city: &CityView) -> &'static str {
    if city.city == view.observation.cities[0].city {
        "capital"
    } else if !city.connection.is_isolated() {
        "connected"
    } else if is_cut_off(view, city) {
        "cut off"
    } else {
        "not connected"
    }
}

pub(crate) fn route(city: &CityView) -> &[LinkId] {
    match &city.connection {
        Connection::Connected(route) => &route.links,
        Connection::Isolated { .. } => &[],
    }
}

pub(crate) fn used(view: &View) -> BTreeSet<LinkId> {
    let cities = view.observation.cities.iter();
    cities.flat_map(route).copied().collect()
}

pub(crate) fn obstacles(view: &View) -> BTreeSet<LinkId> {
    let cities = view.observation.cities.iter();
    let blocked = cities.flat_map(|city| city.connection.obstacles(&view.observation.links));
    blocked.map(|known| known.link.id).collect()
}

fn next_along(known: &KnownLink, at: Hex) -> Option<Hex> {
    let hexes = &known.link.hexes;
    let next = match hexes.iter().position(|&hex| hex == at)? {
        0 => hexes.get(1),
        index if index + 1 == hexes.len() => hexes.get(index - 1),
        _ => return None,
    };
    let across = known.link.ends.into_iter().find_map(|end| match end {
        Place::Border { inside, outside } if inside == at => Some(outside),
        _ => None,
    });
    next.copied().or(across)
}

pub(crate) fn stretches(view: &View, at: Hex, mut nearby: Vec<Stretch>) -> Vec<Stretch> {
    let seen = &view.observation;
    let here = seen.links.iter().filter(|it| it.link.hexes.contains(&at));
    let here: Vec<_> = here.collect();
    let is_crossing = here.len() > 1;
    here.into_iter()
        .map(|known| {
            let id = known.link.id;
            let may_be_closed = known.link.controller.is_some_and(|it| seen.may_close(it));
            let change = if !known.permitted {
                LinkChange::Passage(true)
            } else if known.link.condition == RoadCondition::Damaged {
                LinkChange::Condition(RoadCondition::Complete)
            } else if may_be_closed {
                LinkChange::Passage(false)
            } else {
                LinkChange::Condition(RoadCondition::Damaged)
            };
            let foretold = nearby.iter_mut().find(|it| it.known.link.id == id);
            let after = if let Some(stretch) = foretold {
                std::mem::take(&mut stretch.after)
            } else if seen.may_change_a_route(known, change) {
                let after = seen.preview_link(&view.book, id, change);
                after.unwrap_or_default()
            } else {
                Vec::new()
            };
            let users = seen.cities.iter().filter(|city| route(city).contains(&id));
            Stretch {
                known: known.clone(),
                next: is_crossing.then(|| next_along(known, at)).flatten(),
                users: users.map(|city| city.city).collect(),
                change,
                after,
            }
        })
        .collect()
}

impl WayToJoin {
    pub(crate) fn find(view: &View, city: &CityView) -> Self {
        let seen = &view.observation;
        let ways = seen.road_ways(&view.book, &seen.effects);
        let way = ways.and_then(|ways| ways.from(city.at));
        Self::if_it_joins(view, way, |roads| {
            let after = seen.preview_roads(&view.book, roads);
            after.into_iter().find(|after| after.city == city.city)
        })
    }

    pub(crate) fn for_new_city(view: &View, at: Hex) -> Self {
        let seen = &view.observation;
        let ways = seen.road_ways(&view.book, &seen.effects);
        let way = ways.and_then(|ways| ways.from_new_city(at));
        Self::if_it_joins(view, way, |roads| {
            seen.preview_founding(&view.book, at, roads).ok()
        })
    }

    fn if_it_joins(
        view: &View,
        way: Option<RoadWay>,
        city_with: impl Fn(&[Hex]) -> Option<CityView>,
    ) -> Self {
        let seen = &view.observation;
        if let Some(way) = way
            && let Some(city) = city_with(&way.unpaved)
            && let Connection::Connected(route) = &city.connection
        {
            let owner = |link: &LinkId| seen.map.tiles.get(&link.from)?.foreign_owner;
            let owners = route.links.iter().filter_map(owner);
            return Self::Road {
                way,
                uncertain: route.uncertain,
                needs_passage: owners.filter(|&it| seen.may_close(it)).collect(),
            };
        }
        let road = view.book.road();
        let missing = road.and_then(|road| view.book.technology_missing_for(road, &seen.effects));
        missing.map_or(Self::Unknown, |id| Self::Needs(id.to_owned()))
    }
}

pub(crate) fn gold_from_connection(view: &View, city: &CityView) -> Quantity {
    let seen = &view.observation;
    let land = city.territory.iter().filter(|&&at| at != city.at);
    let land = land.filter_map(|at| seen.map.tiles.get(at));
    let gold_while = |connected| {
        let situation = Situation {
            connected,
            ..city.situation(seen.next_settlement())
        };
        let land = land.clone().map(|seen| seen.tile);
        let ledger = view
            .book
            .forecast(&seen.effects, situation, &city.locked_tiles, land);
        let ledger = view.book.lowered(ledger, &[], city.discontent);
        ledger.total.gold
    };
    gold_while(true) - gold_while(false)
}
