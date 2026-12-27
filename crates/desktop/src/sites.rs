use std::collections::{BTreeMap, BTreeSet};

use session::Standing;
use sim::{
    ActorId, Barred, CITY_SPACING, CityView, Hex, Journeys, NaturalWonder, Observation, Resource,
    ResourceKind, UnitId, UnitKind, WORK_RADIUS,
};

use crate::desk::View;
use crate::network::WayToJoin;

pub(crate) const GROWN: u32 = 5;

pub(crate) struct Weighed {
    pub(crate) at: Hex,
    pub(crate) prospects: Result<Prospects, Barred>,
}

pub(crate) struct Prospects {
    pub(crate) founded: CityView,
    pub(crate) grown: CityView,
    pub(crate) finds: Finds,
    pub(crate) land: Land,
    pub(crate) nearest: Option<(Hex, u32)>,
    pub(crate) way_to_capital: Option<WayToJoin>,
    pub(crate) hidden_city_of: Option<ActorId>,
    pub(crate) other_settler_to: Option<Hex>,
}

#[derive(Default)]
pub(crate) struct Finds {
    pub(crate) resources: BTreeMap<Resource, u32>,
    pub(crate) new_luxuries: BTreeSet<Resource>,
    pub(crate) wonders: Vec<NaturalWonder>,
}

#[derive(Default)]
pub(crate) struct Land {
    pub(crate) hexes: usize,
    pub(crate) taken: usize,
    pub(crate) shared: usize,
    pub(crate) unexplored: usize,
    pub(crate) out_of_sight: usize,
}

pub(crate) fn marked(view: &View, settler: UnitId, journeys: &Journeys) -> Vec<Hex> {
    let reserved = destinations_of_others(view, settler).collect();
    session::sites_worth_settling(&view.observation, &view.book, journeys, &reserved)
}

fn destinations_of_others(view: &View, settler: UnitId) -> impl Iterator<Item = Hex> {
    let others = view.standing.iter().filter(move |(id, _)| **id != settler);
    others.filter_map(|(&id, standing)| match *standing {
        Standing::GoTo(to) if view.unit(id)?.kind == UnitKind::Settler => Some(to),
        _ => None,
    })
}

pub(crate) fn weigh(view: &View, settler: UnitId, at: Hex) -> Weighed {
    let seen = &view.observation;
    let founded = seen.preview_founding(&view.book, at, &[]);
    let prospects = founded.map(|founded| {
        let grown = seen.preview_grown(&view.book, &founded, GROWN);
        let stands_there = view.unit(settler).is_some_and(|unit| unit.at == at);
        let nearest = seen.known_centers().map(|city| (city.distance(at), city));
        let mut others = destinations_of_others(view, settler);
        Prospects {
            finds: Finds::on(view, &grown),
            land: Land::around(seen, &grown),
            nearest: nearest.min().map(|(distance, city)| (city, distance)),
            way_to_capital: (!seen.cities.is_empty()).then(|| WayToJoin::for_new_city(view, at)),
            hidden_city_of: hidden_city_near(seen, at).filter(|_| !stands_there),
            other_settler_to: others.find(|to| to.distance(at) < CITY_SPACING),
            founded,
            grown,
        }
    });
    Weighed { at, prospects }
}

impl Finds {
    fn on(view: &View, city: &CityView) -> Self {
        let tiles = &view.observation.map.tiles;
        let mut finds = Self::default();
        for seen in city.territory.iter().filter_map(|at| tiles.get(at)) {
            if let Some(resource) = seen.tile.resource {
                *finds.resources.entry(resource).or_default() += 1;
            }
            finds.wonders.extend(seen.tile.wonder);
        }
        let own = view.observation.cities.iter();
        let own = own.flat_map(|city| &city.territory);
        let own = own.filter_map(|at| tiles.get(at)?.tile.resource);
        let own: BTreeSet<_> = own.collect();
        let is_new = |resource: &Resource| {
            view.book.resource_kind(*resource) == Some(ResourceKind::Luxury)
                && !own.contains(resource)
        };
        finds.new_luxuries = finds.resources.keys().copied().filter(is_new).collect();
        finds
    }
}

impl Land {
    fn around(seen: &Observation, grown: &CityView) -> Self {
        let center = grown.at;
        let own_land: BTreeSet<_> = seen
            .cities
            .iter()
            .flat_map(|city| &city.territory)
            .collect();
        let cities: Vec<_> = seen.known_centers().collect();
        let mut land = Self::default();
        for at in seen.map.size.hexes_within(center, WORK_RADIUS) {
            if at == center {
                continue;
            }
            land.hexes += 1;
            let known = seen.map.tiles.get(&at);
            if known.is_none() {
                land.unexplored += 1;
            } else if !seen.map.visible.contains(&at) {
                land.out_of_sight += 1;
            }
            if own_land.contains(&at) || known.is_some_and(|it| it.foreign_owner.is_some()) {
                land.taken += 1;
            } else if cities.iter().any(|&city| holds(city, at)) {
                land.shared += 1;
            }
        }
        land
    }
}

fn hidden_city_near(seen: &Observation, site: Hex) -> Option<ActorId> {
    let map = &seen.map;
    let centers: Vec<_> = seen.known_centers().collect();
    let owner_of = |at: &Hex| map.tiles.get(at)?.foreign_owner;
    let is_explained = |land: Hex, owner: ActorId| {
        let mut centers = centers.iter();
        centers.any(|city| owner_of(city) == Some(owner) && holds(*city, land))
    };
    let may_hide_a_city = |at: &Hex| {
        let is_open = map.tiles.get(at).is_none_or(|seen| {
            seen.foreign_owner.is_none() && seen.tile.terrain.land_cost().is_some()
        });
        let mut others = centers.iter();
        is_open
            && !map.visible.contains(at)
            && others.all(|city| city.distance(*at) >= CITY_SPACING)
    };
    let hidden = map.size.hexes_within(site, WORK_RADIUS);
    hidden.filter(may_hide_a_city).find_map(|center| {
        let mut land = map.size.hexes_within(center, WORK_RADIUS);
        land.find_map(|at| owner_of(&at).filter(|&owner| !is_explained(at, owner)))
    })
}

fn holds(city: Hex, land: Hex) -> bool {
    city.distance(land) <= u32::from(WORK_RADIUS)
}
