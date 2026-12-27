use std::collections::BTreeMap;
use std::num::NonZeroU16;

use rivals::{Memory, Turn};
use session::Session;
use sim::{
    ActorId, Climate, Event, Hex, MapDefinition, MapSize, RivalDefinition, Settler, Terrain,
    TileDefinition, UnitDefinition, UnitId, UnitKind, WorldDefinition, Yields,
};

pub const HUMAN: ActorId = ActorId(1);
pub const RIVAL: ActorId = ActorId(2);
pub const SIZE: MapSize = MapSize {
    columns: NonZeroU16::new(24).unwrap(),
    rows: NonZeroU16::new(14).unwrap(),
};

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d049bb133111eb);
        (mixed ^ (mixed >> 31)) % sides
    }
}

pub fn whole_map() -> impl Iterator<Item = Hex> {
    SIZE.hexes_within(Hex { column: 0, row: 0 }, u16::MAX)
}

fn random_tile(at: Hex, barrier: u64, dice: &mut Dice) -> TileDefinition {
    let roll = dice.roll(100);
    let mut richness = |base: u32| base + dice.roll(3) as u32;
    let (terrain, mut yields) = if roll < barrier / 2 {
        (Terrain::Mountain, Yields::default())
    } else if roll < barrier {
        let food = richness(0);
        (
            Terrain::Coast,
            Yields {
                food,
                gold: 1,
                ..Yields::default()
            },
        )
    } else if roll < barrier + 20 {
        let production = richness(1);
        (
            Terrain::Hill,
            Yields {
                production,
                ..Yields::default()
            },
        )
    } else if roll < barrier + 35 {
        (
            Terrain::Woodland,
            Yields {
                food: 1,
                production: 1,
                ..Yields::default()
            },
        )
    } else {
        let food = richness(1);
        (
            Terrain::Plain,
            Yields {
                food,
                ..Yields::default()
            },
        )
    };
    match dice.roll(24) {
        0 => yields.science += 1,
        1 => yields.culture += 1,
        2 => yields.gold += 2,
        _ => {}
    }
    TileDefinition {
        at,
        terrain,
        climate: Climate::default(),
        feature: None,
        yields,
        improvement: None,
        resource: None,
        road: None,
    }
}

fn start_units(
    owner: ActorId,
    near: Hex,
    tiles: &BTreeMap<Hex, TileDefinition>,
) -> [UnitDefinition; 3] {
    let open = |at: &Hex| tiles[at].terrain.land_cost().is_some();
    let (at, scout) = whole_map()
        .filter(open)
        .filter_map(|at| Some((at, SIZE.neighbors(at).find(open)?)))
        .min_by_key(|&(at, _)| (at.distance(near), at))
        .unwrap();
    let unit = |id, kind, at| UnitDefinition {
        id: UnitId(id),
        owner,
        kind,
        at,
    };
    [
        unit(1, UnitKind::Settler, at),
        unit(2, UnitKind::Warrior, at),
        unit(3, UnitKind::Scout, scout),
    ]
}

pub fn world(tiles: BTreeMap<Hex, TileDefinition>, rivers: Vec<[Hex; 2]>) -> WorldDefinition {
    let [settler, others @ ..] = start_units(HUMAN, Hex { column: 4, row: 7 }, &tiles);
    let rivals = start_units(RIVAL, Hex { column: 19, row: 7 }, &tiles);
    WorldDefinition {
        seed: 0,
        map: MapDefinition {
            columns: SIZE.columns,
            rows: SIZE.rows,
            tiles: tiles.into_values().collect(),
            rivers,
        },
        city_center: Yields {
            food: 3,
            production: 2,
            gold: 1,
            science: 2,
            culture: 1,
        },
        buildings: Vec::new(),
        sources: Vec::new(),
        rivals: vec![RivalDefinition {
            actor: RIVAL,
            civilization: None,
            computer: true,
            sources: Vec::new(),
        }],
        settler: Settler {
            id: settler.id,
            at: settler.at,
        },
        actor: HUMAN,
        civilization: None,
        units: others.into_iter().chain(rivals).collect(),
        cities: Vec::new(),
        passage_rights: Vec::new(),
    }
}

pub fn frontier(seed: u64) -> WorldDefinition {
    let mut dice = Dice(seed);
    let barrier = 4 + dice.roll(18);
    let tiles = whole_map()
        .map(|at| (at, random_tile(at, barrier, &mut dice)))
        .collect();
    let rivers = whole_map()
        .flat_map(|at| SIZE.neighbors(at).map(move |to| [at, to]))
        .filter(|[at, to]| at < to && dice.roll(20) == 0)
        .collect();
    WorldDefinition {
        seed,
        ..world(tiles, rivers)
    }
}

pub fn play_human(game: &mut Session, memory: &mut Memory) -> Vec<Event> {
    let mut turn = Turn::new(memory);
    let round = game.world().round();
    loop {
        let decision = turn.next(&game.world().observe(), game.world().rulebook());
        let committed = game.play(HUMAN, &decision.order).unwrap();
        if game.world().round() != round {
            return committed.events;
        }
    }
}
