use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::num::NonZeroU16;
use std::path::Path;

use rivals::{Memory, Turn};
use serde::Serialize;
use serde_json::{Value, json};
use session::{News, Notice, Session};
use sim::{
    ActorId, Climate, Hex, Improvement, MapDefinition, MapSize, Order, Resource, RivalDefinition,
    RoadCondition, Settler, Terrain, TileDefinition, UnitDefinition, UnitId, UnitKind, WORK_RADIUS,
    WorldDefinition, Yields, fingerprint,
};

pub const SEED: u64 = 16;
pub const ROUND: u32 = 250;
pub const EMPIRES: u32 = 8;
pub const CITY_STATES: u32 = 16;
pub const SIZE: MapSize = MapSize {
    columns: NonZeroU16::new(80).unwrap(),
    rows: NonZeroU16::new(52).unwrap(),
};
pub const HUMAN: ActorId = ActorId(1);
const FIRST_CITIES_RULES: &str = include_str!("../../../../scenarios/rules/first-cities.json");
const KEPT_ENTRIES: [&str; 10] = [
    "settler",
    "worker",
    "swordsman",
    "farm",
    "mine",
    "road",
    "wheat",
    "silver",
    "iron",
    "day_labor",
];
const IMPROVEMENTS: [&str; 2] = ["farm", "mine"];
const CITY_CENTER: Yields = Yields {
    food: 3,
    production: 2,
    gold: 1,
    science: 2,
    culture: 1,
};
const EMPIRE_ARMY: [(UnitKind, usize); 3] = [
    (UnitKind::Warrior, 34),
    (UnitKind::Scout, 4),
    (UnitKind::Worker, 8),
];
const CITY_STATE_ARMY: [(UnitKind, usize); 2] = [(UnitKind::Warrior, 1), (UnitKind::Worker, 1)];
const CITY_STATE_KNOWLEDGE: u32 = 12;
const STALEST_SIGHT: u64 = 40;
const SAMPLED_ROUNDS: u32 = 2;

const TECHNOLOGIES: usize = 80;
const KNOWN_TECHNOLOGIES: usize = 72;
const TECHNOLOGIES_PER_ERA: usize = 10;
const EMPIRE_WIDE: usize = 235;
const HELD_EMPIRE_WIDE: usize = 57;
const YIELDS: [&str; 5] = ["production", "science", "gold", "culture", "food"];

pub fn roll(what: impl Serialize, sides: u64) -> u64 {
    (fingerprint(&(SEED, what)) >> 20) % sides
}

pub fn is_city_state(actor: ActorId) -> bool {
    actor.0 > EMPIRES
}

pub struct Holdings {
    pub rules: String,
    technologies: Vec<String>,
    empire_wide: Vec<String>,
    buildings: Vec<String>,
    research: Vec<String>,
    grants_paid: Vec<&'static str>,
    workers: u32,
}

impl Holdings {
    pub fn late_game() -> Self {
        let technology = |index: usize| format!("technology_{index:02}");
        let building = |index: usize| format!("building_{index:02}");
        let policy = |index: usize| format!("policy_{index:03}");
        let unlocked: Vec<_> = IMPROVEMENTS
            .map(String::from)
            .into_iter()
            .chain((0..).map(building))
            .take(TECHNOLOGIES)
            .collect();
        let flat = |index: usize, amount: usize| json!({"kind": {"yield": YIELDS[index % 5]}, "amount": {"flat": amount}});
        let percent = |index: usize, amount: usize, conditions: Value| {
            json!({
                "kind": {"yield": YIELDS[index % 4]},
                "amount": {"percent": amount},
                "conditions": conditions
            })
        };
        let mut entries: Value = serde_json::from_str(FIRST_CITIES_RULES).unwrap();
        let entries = entries["entries"].as_object_mut().unwrap();
        entries.retain(|id, entry| {
            KEPT_ENTRIES.contains(&&**id) || entry["source"].get("civilization").is_some()
        });
        for (index, target) in unlocked.iter().enumerate() {
            let first_era = index < TECHNOLOGIES_PER_ERA;
            let prerequisites = if first_era {
                Vec::new()
            } else {
                let before = index - TECHNOLOGIES_PER_ERA;
                vec![technology(before), technology(before + 1)]
            };
            let mut bonus = flat(index, 1);
            if index.is_multiple_of(4) {
                bonus["per"] = json!({"worked_improvement": "mine"});
            }
            let unlock = |target: &str| json!({"kind": {"unlock": target}, "amount": {"flat": 1}});
            let mut effects = vec![unlock(target), bonus];
            if index == 0 {
                effects.push(unlock("road"));
            }
            entries.insert(
                technology(index),
                json!({
                    "source": {"technology": {
                        "era": "ancient",
                        "cost": 2_000 + 10 * index,
                        "prerequisites": prerequisites
                    }},
                    "effects": effects
                }),
            );
        }
        let buildings = &unlocked[IMPROVEMENTS.len()..];
        for (index, id) in buildings.iter().enumerate() {
            let needs = match index.checked_sub(TECHNOLOGIES_PER_ERA) {
                Some(earlier) => json!([{"building": buildings[earlier]}]),
                None => json!([]),
            };
            entries.insert(
                id.clone(),
                json!({
                    "source": {"building": {"cost": 900 + 10 * index, "requires_unlock": true}},
                    "effects": [flat(index, 1 + index % 3), percent(index + 1, 2, needs)]
                }),
            );
        }
        for index in 0..EMPIRE_WIDE {
            let condition = match index % 3 {
                0 => json!([]),
                1 => json!(["golden_age"]),
                _ => json!([{"building": buildings[index % buildings.len()]}]),
            };
            entries.insert(
                policy(index),
                json!({
                    "source": "policy",
                    "effects": [percent(index, 2, condition), flat(index + 1, 1)]
                }),
            );
        }
        entries.insert(
            "golden_age".into(),
            json!({
                "source": {"golden_age": {"rounds": 60}},
                "effects": [percent(0, 20, json!([]))]
            }),
        );
        Self {
            rules: json!({"version": 1, "entries": entries}).to_string(),
            technologies: (0..KNOWN_TECHNOLOGIES).map(technology).collect(),
            empire_wide: (0..HELD_EMPIRE_WIDE)
                .map(policy)
                .chain(["golden_age".into()])
                .collect(),
            buildings: buildings[..KNOWN_TECHNOLOGIES - IMPROVEMENTS.len()].to_vec(),
            research: vec![technology(KNOWN_TECHNOLOGIES)],
            grants_paid: Vec::new(),
            workers: 0,
        }
    }

    pub fn first_cities() -> Self {
        let file: Value = serde_json::from_str(FIRST_CITIES_RULES).unwrap();
        let sources = |kind: &str| {
            let entries = file["entries"].as_object().unwrap().iter();
            entries
                .filter(|(_, entry)| entry["source"].get(kind).is_some() || entry["source"] == kind)
                .map(|(id, _)| id.clone())
                .collect::<Vec<_>>()
        };
        Self {
            rules: FIRST_CITIES_RULES.into(),
            technologies: sources("technology"),
            empire_wide: [sources("policy"), sources("golden_age")].concat(),
            buildings: sources("building"),
            research: Vec::new(),
            grants_paid: vec!["workshop"],
            workers: 1,
        }
    }

    fn effects(&self, actor: ActorId, cities: usize) -> Value {
        let empire_wide = self.empire_wide.iter().filter(|_| !is_city_state(actor));
        let acquired: BTreeMap<_, _> = self
            .technologies
            .iter()
            .chain(empire_wide)
            .map(|id| (id, ROUND - 2))
            .collect();
        let buildings: BTreeMap<_, _> = (1..=cities)
            .map(|city| (city, self.buildings_in(actor, city)))
            .collect();
        json!({
            "acquired": acquired,
            "buildings": buildings,
            "grants_paid": self.grants_paid,
            "workers": self.workers
        })
    }

    fn buildings_in(&self, actor: ActorId, city: usize) -> BTreeSet<&String> {
        let missing = if is_city_state(actor) { 50 } else { 14 };
        let built = |id: &&String| roll((actor, city, id), 100) >= missing;
        self.buildings.iter().filter(built).collect()
    }

    fn queue(&self, actor: ActorId, city: usize) -> [&str; 1] {
        let built = self.buildings_in(actor, city);
        let mut missing = self.buildings.iter().filter(|id| !built.contains(id));
        [missing.next().map_or("day_labor", String::as_str)]
    }
}

pub struct Site {
    pub owner: ActorId,
    pub at: Hex,
}

pub fn everywhere() -> impl Iterator<Item = Hex> {
    SIZE.hexes_within(Hex { column: 0, row: 0 }, u16::MAX)
}

pub fn sites() -> Vec<Site> {
    let mut sites = Vec::new();
    for line in 0..8 {
        for place in 0..16 {
            let block = u32::from(place) / 4;
            let owner = match line {
                0..=2 => 1 + block,
                5..=7 => 5 + block,
                _ if place % 2 == 0 => {
                    1 + EMPIRES + 8 * (u32::from(line) - 3) + u32::from(place) / 2
                }
                _ => continue,
            };
            sites.push(Site {
                owner: ActorId(owner),
                at: Hex {
                    column: 2 + 5 * place,
                    row: 3 + 6 * line,
                },
            });
        }
    }
    sites
}

pub struct Land {
    pub sites: Vec<Site>,
    pub tiles: BTreeMap<Hex, TileDefinition>,
    city_at: BTreeMap<Hex, usize>,
}

impl Land {
    pub fn new() -> Self {
        let sites = sites();
        let city_at: BTreeMap<_, _> = everywhere()
            .filter_map(|at| {
                let distances = sites.iter().map(|site| site.at.distance(at));
                let (distance, city) = distances.zip(0..).min()?;
                (distance <= u32::from(WORK_RADIUS)).then_some((at, city))
            })
            .collect();
        let tiles = everywhere()
            .map(|at| {
                let center = sites.iter().any(|site| site.at == at);
                (at, tile(at, city_at.contains_key(&at), center))
            })
            .collect();
        Self {
            sites,
            tiles,
            city_at,
        }
    }

    pub fn owner(&self, at: Hex) -> Option<ActorId> {
        self.city_at.get(&at).map(|&city| self.sites[city].owner)
    }

    pub fn is_center(&self, at: Hex) -> bool {
        self.city_at
            .get(&at)
            .is_some_and(|&city| self.sites[city].at == at)
    }

    fn city_name(&self, center: Hex) -> String {
        format!("Site {}", self.city_at[&center] + 1)
    }

    pub fn is_passable(&self, at: Hex) -> bool {
        self.tiles[&at].terrain.land_cost().is_some()
    }

    pub fn centers(&self, owner: ActorId) -> Vec<Hex> {
        let own = self.sites.iter().filter(|site| site.owner == owner);
        own.map(|site| site.at).collect()
    }

    fn territory(&self, center: Hex) -> Vec<Hex> {
        let city = self.city_at[&center];
        let own = self.city_at.iter().filter(|&(_, &other)| other == city);
        own.map(|(&at, _)| at).collect()
    }

    fn army(&self, owner: ActorId) -> Vec<UnitDefinition> {
        let mut posts: Vec<_> = self
            .city_at
            .keys()
            .copied()
            .filter(|&at| {
                self.owner(at) == Some(owner) && !self.is_center(at) && self.is_passable(at)
            })
            .collect();
        posts.sort_by_key(|&at| (roll((at, "post"), 1000), at));
        let army = if is_city_state(owner) {
            &CITY_STATE_ARMY[..]
        } else {
            &EMPIRE_ARMY[..]
        };
        let kinds = army
            .iter()
            .flat_map(|&(kind, count)| std::iter::repeat_n(kind, count));
        kinds
            .zip(posts)
            .zip(2..)
            .map(|((kind, at), id)| UnitDefinition {
                id: UnitId(id),
                owner,
                kind,
                at,
            })
            .collect()
    }
}

fn tile(at: Hex, owned: bool, center: bool) -> TileDefinition {
    let mut yields = Yields::default();
    let terrain = match roll((at, "terrain"), 100) {
        _ if center => Terrain::Plain,
        _ if !owned => Terrain::Coast,
        0..4 => Terrain::Mountain,
        4..10 => Terrain::Coast,
        10..32 => Terrain::Hill,
        32..45 => Terrain::Woodland,
        _ => Terrain::Plain,
    };
    let richness = roll((at, "richness"), 3) as u32;
    let improved = owned && !center && roll((at, "improved"), 100) < 85;
    let is_paved =
        owned && terrain.land_cost().is_some() && (center || roll((at, "road"), 100) < 85);
    let mut improvement = None;
    match terrain {
        Terrain::Mountain => {}
        Terrain::Coast => {
            yields.food = richness;
            yields.gold = 1;
        }
        Terrain::Woodland => {
            yields.food = 1;
            yields.production = 1;
        }
        Terrain::Plain => {
            yields.food = 1 + richness + 2 * u32::from(improved);
            improvement = improved.then(|| Improvement::named("farm"));
        }
        Terrain::Hill => {
            yields.production = 1 + richness + 2 * u32::from(improved);
            improvement = improved.then(|| Improvement::named("mine"));
        }
    }
    match roll((at, "special"), 12) {
        0 => yields.science += 2,
        1 => yields.culture += 2,
        2 => yields.gold += 3,
        _ => {}
    }
    TileDefinition {
        at,
        terrain,
        climate: Climate::default(),
        feature: None,
        yields,
        improvement,
        resource: improvement.and_then(|_| deposit(at, terrain)),
        road: is_paved.then_some(RoadCondition::Complete),
    }
}

fn deposit(at: Hex, terrain: Terrain) -> Option<Resource> {
    let found = match (terrain, roll((at, "deposit"), 6)) {
        (Terrain::Plain, 0) => "wheat",
        (Terrain::Hill, 0) => "silver",
        (Terrain::Hill, 1) => "iron",
        _ => return None,
    };
    Some(Resource::named(found))
}

pub fn definition(land: &Land) -> WorldDefinition {
    let seats = (1..=EMPIRES + CITY_STATES).map(ActorId);
    let rivers = everywhere()
        .flat_map(|at| SIZE.neighbors(at).map(move |to| [at, to]))
        .filter(|[at, to]| at < to && land.is_passable(*at) && roll((at, to), 20) == 0)
        .collect();
    WorldDefinition {
        seed: SEED,
        map: MapDefinition {
            columns: SIZE.columns,
            rows: SIZE.rows,
            tiles: land.tiles.values().copied().collect(),
            rivers,
        },
        city_center: CITY_CENTER,
        buildings: Vec::new(),
        sources: Vec::new(),
        rivals: seats
            .clone()
            .filter(|&actor| actor != HUMAN)
            .map(|actor| RivalDefinition {
                actor,
                civilization: None,
                computer: true,
                sources: Vec::new(),
            })
            .collect(),
        settler: Settler {
            id: UnitId(1),
            at: land.centers(HUMAN)[0],
        },
        actor: HUMAN,
        civilization: None,
        units: seats.flat_map(|actor| land.army(actor)).collect(),
        cities: Vec::new(),
        passage_rights: Vec::new(),
    }
}

fn cities(land: &Land, holdings: &Holdings, actor: ActorId) -> Value {
    let centers = land.centers(actor);
    let numbered = centers.into_iter().zip(1..);
    let cities = numbered.map(|(at, id): (Hex, usize)| {
        let territory = land.territory(at);
        json!({
            "id": id,
            "at": at,
            "name": land.city_name(at),
            "claims": territory.len().saturating_sub(7),
            "territory": territory,
            "culture_stored": 0,
            "population": 14 + roll((actor, id), 8),
            "food_stored": 0,
            "locked_tiles": [],
            "queue": holdings.queue(actor, id),
            "progress": {},
            "production_overflow": roll((actor, id, "overflow"), 900)
        })
    });
    cities.collect()
}

fn seen_tiles(land: &Land, actor: ActorId) -> Value {
    let centers = land.centers(actor);
    let known = |at: &Hex| {
        !is_city_state(actor)
            || centers
                .iter()
                .any(|center| center.distance(*at) <= CITY_STATE_KNOWLEDGE)
    };
    let tiles = land.tiles.values().filter(|tile| known(&tile.at));
    tiles
        .map(|tile| {
            let owner = land.owner(tile.at).filter(|&owner| owner != actor);
            json!({
                "tile": tile,
                "last_seen": u64::from(ROUND) - roll((actor, tile.at), STALEST_SIGHT),
                "foreign_owner": owner,
                "foreign_city": (owner.is_some() && land.is_center(tile.at))
                    .then(|| land.city_name(tile.at))
            })
        })
        .collect()
}

pub fn write_save(path: &Path, holdings: &Holdings) {
    let land = Land::new();
    let definition = definition(&land);
    let session = Session::new(definition.clone(), &holdings.rules).unwrap();
    session.save(path).unwrap();
    edit(path, |payload| {
        payload["notices"] = json!([Notice {
            round: ROUND,
            at: land.centers(HUMAN)[0],
            kind: News::Turn,
        }]);
        let position = &mut payload["position"];
        position["round"] = json!(ROUND);
        for actor in position["actors"].as_array_mut().unwrap() {
            let id: ActorId =
                serde_json::from_value(actor["exploration"]["view"]["actor"].clone()).unwrap();
            let empire = &mut actor["empire"];
            let cities = cities(&land, holdings, id);
            empire["effects"] = holdings.effects(id, cities.as_array().unwrap().len());
            empire["cities"] = cities;
            empire["gold"] = json!(200);
            empire["research"]["queue"] = json!(holdings.research);
            let begun = holdings.research.iter();
            let begun = begun.map(|goal| (goal, 1 + roll((id, "research"), 3_000)));
            empire["research"]["progress"] = json!(begun.collect::<BTreeMap<_, _>>());
            let exploration = &mut actor["exploration"];
            exploration["met"] = json!(
                definition
                    .rivals
                    .iter()
                    .map(|r| r.actor)
                    .collect::<Vec<_>>()
            );
            let view = &mut exploration["view"];
            view["tiles"] = seen_tiles(&land, id);
            view["rivers"] = json!(definition.map.rivers);
            let units = view["units"].as_array_mut().unwrap();
            units.retain(|unit| unit["kind"] != "settler");
        }
    });
}

pub fn play_human_orders(game: &mut Session, memory: &mut Memory) -> Vec<Order> {
    let mut turn = Turn::new(memory);
    let mut given = Vec::new();
    loop {
        let decision = turn.next(&game.world().observe(), game.world().rulebook());
        if decision.order == Order::EndTurn {
            return given;
        }
        game.play(HUMAN, &decision.order).unwrap();
        given.push(decision.order);
    }
}

pub fn write_save_with_history(path: &Path, holdings: &Holdings) {
    write_save(path, holdings);
    let mut game = Session::load(path, &holdings.rules).unwrap();
    let mut memory = Memory::default();
    while game.world().round() < ROUND + SAMPLED_ROUNDS {
        play_human_orders(&mut game, &mut memory);
        game.play(HUMAN, &Order::EndTurn).unwrap();
    }
    let sample = path.with_extension("sample");
    game.save(&sample).unwrap();
    let played: Value = serde_json::from_slice(&fs::read(&sample).unwrap()).unwrap();
    fs::remove_file(sample).unwrap();
    let records = played["payload"]["history"].as_array().unwrap();
    let length = records.len() * (ROUND / SAMPLED_ROUNDS) as usize;
    let history: Vec<_> = records.iter().cycle().take(length).collect();
    edit(path, |payload| payload["history"] = json!(history));
}

pub fn edit(path: &Path, change: impl FnOnce(&mut Value)) {
    let mut data: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    change(&mut data["payload"]);
    data["checksum"] = json!(fingerprint(&data["payload"]));
    fs::write(path, data.to_string()).unwrap();
}
