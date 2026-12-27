use std::collections::BTreeSet;

use sim::{
    ActorId, CityDefinition, CityStateDefinition, Content, RivalDefinition, Settler,
    UnitDefinition, UnitId, UnitKind, WorldDefinition, Yields, fingerprint,
};
use worldgen::{GeneratedWorld, Plan, generate};

use crate::{Session, content};

const CITY_CENTER: Yields = Yields {
    food: 3,
    production: 2,
    gold: 1,
    science: 2,
    culture: 1,
};

fn dealt<'a>(purpose: &str, seed: u64, ids: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut ids: Vec<_> = ids.map(str::to_owned).collect();
    ids.sort_by_cached_key(|id| fingerprint(&(purpose, seed, id)));
    ids
}

pub fn campaign(world: &GeneratedWorld, content: &Content) -> Result<WorldDefinition, String> {
    let size = Plan::STANDARD.size;
    let open = world.map.tiles.iter();
    let open = open.filter(|tile| tile.terrain.land_cost().is_some());
    let open: BTreeSet<_> = open.map(|tile| tile.at).collect();
    let empires = world.empires.len() as u32;
    let starts = world.empires.iter().map(|home| home.start);
    let units = starts.zip(1..).flat_map(|(start, seat)| {
        let mut beside = size.neighbors(start);
        let scout = beside.find(|at| open.contains(at));
        [
            (1, UnitKind::Settler, start),
            (2, UnitKind::Warrior, start),
            (3, UnitKind::Scout, scout.expect("a start has a way out")),
        ]
        .map(|(id, kind, at)| UnitDefinition {
            id: UnitId(id),
            owner: ActorId(seat),
            kind,
            at,
        })
    });
    let mut units = units.collect::<Vec<_>>().into_iter();
    let settler = units.next().expect("a world has a first start");

    let mut civilizations =
        dealt("civilizations", world.seed, content.civilization_ids()).into_iter();
    let civilization = civilizations.next();
    let rivals = (2..=empires).map(|seat| RivalDefinition {
        actor: ActorId(seat),
        civilization: civilizations.next(),
        computer: true,
        sources: Vec::new(),
    });
    let rivals = rivals.collect();

    let identities = dealt("city-states", world.seed, content.city_state_ids());
    let needed = world.city_states.len();
    if identities.len() < needed {
        return Err(format!(
            "the rules name {} city-states and a world needs {needed}",
            identities.len()
        ));
    }
    let seats = (empires + 1..).map(ActorId);
    let (city_states, cities) = seats
        .zip(identities)
        .zip(&world.city_states)
        .map(|((actor, identity), &at)| {
            let state = CityStateDefinition {
                actor,
                identity,
                computer: true,
            };
            (state, CityDefinition::new(actor, at))
        })
        .unzip();
    Ok(WorldDefinition {
        seed: world.seed,
        map: world.map.clone(),
        city_center: CITY_CENTER,
        buildings: Vec::new(),
        sources: Vec::new(),
        rivals,
        city_states,
        settler: Settler {
            id: settler.id,
            at: settler.at,
        },
        actor: ActorId(1),
        civilization,
        units: units.collect(),
        cities,
        passage_rights: Vec::new(),
    })
}

impl Session {
    pub fn campaign(rules: &str, seed: u64) -> Result<Self, String> {
        let content = content(rules)?;
        let world = generate(Plan::STANDARD, &content, seed).map_err(|e| e.to_string())?;
        Self::new(campaign(&world, &content)?, rules)
    }

    pub fn seed(&self) -> u64 {
        self.initial.seed
    }
}
