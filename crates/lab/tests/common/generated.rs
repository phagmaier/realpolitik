use std::collections::BTreeSet;

use sim::{
    ActorId, RivalDefinition, Settler, UnitDefinition, UnitId, UnitKind, WorldDefinition, Yields,
};
use worldgen::{GeneratedWorld, Plan};

pub const SHIPPED: &str = include_str!("../../../../content/rules.json");

pub fn campaign(world: &GeneratedWorld, computer: bool) -> WorldDefinition {
    let size = Plan::STANDARD.size;
    let open = world.map.tiles.iter();
    let open = open.filter(|tile| tile.terrain.land_cost().is_some());
    let open: BTreeSet<_> = open.map(|tile| tile.at).collect();
    let starts = world.empires.iter().map(|home| home.start);
    let units = starts.zip(1..).flat_map(|(start, seat)| {
        let mut beside = size.neighbors(start);
        let scout = beside.find(|at| open.contains(at)).unwrap();
        [
            (1, UnitKind::Settler, start),
            (2, UnitKind::Warrior, start),
            (3, UnitKind::Scout, scout),
        ]
        .map(|(id, kind, at)| UnitDefinition {
            id: UnitId(id),
            owner: ActorId(seat),
            kind,
            at,
        })
    });
    let mut units = units.collect::<Vec<_>>().into_iter();
    let settler = units.next().unwrap();
    let rivals = (2..=world.empires.len() as u32).map(|seat| RivalDefinition {
        actor: ActorId(seat),
        civilization: None,
        computer,
        sources: Vec::new(),
    });
    WorldDefinition {
        seed: world.seed,
        map: world.map.clone(),
        city_center: Yields {
            food: 3,
            production: 2,
            gold: 1,
            science: 2,
            culture: 1,
        },
        buildings: Vec::new(),
        sources: Vec::new(),
        rivals: rivals.collect(),
        settler: Settler {
            id: settler.id,
            at: settler.at,
        },
        actor: ActorId(1),
        civilization: None,
        units: units.collect(),
        cities: Vec::new(),
        passage_rights: Vec::new(),
    }
}
