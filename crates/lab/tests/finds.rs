#[allow(dead_code)]
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use common::{RULES, assert_rejected, run_text, with_happiness};
use rivals::{Decision, Goal};
use serde_json::{Value, json};
use session::{News, Session};
use sim::{
    ActorId, Content, Event, Hex, Improvement, NaturalWonder, Observation, Order, Refusal,
    Resource, UnitId, WorldDefinition, Yields,
};

const SCOUT: u32 = 2;
const WORKER: u32 = 3;
const RUINS: Hex = hex(5, 2);
const VINES: Hex = hex(6, 6);
type Change<'a> = &'a dyn Fn(&mut Value);

const FINDS: [&str; 5] = ["charts", "hoard", "relics", "survivors", "tablets"];

const fn hex(column: u16, row: u16) -> Hex {
    Hex { column, row }
}

fn rules() -> String {
    let gives = |kind: Value, amount: u16| json!([{"kind": kind, "amount": {"flat": amount}}]);
    let mut rules: Value = serde_json::from_str(RULES).unwrap();
    let entries = rules["entries"].as_object_mut().unwrap();
    for (id, kind, amount) in [
        ("hoard", json!({"pay": "gold"}), 30),
        ("charts", json!("chart"), 5),
        ("tablets", json!({"pay": "science"}), 12),
        ("relics", json!({"pay": "culture"}), 10),
        ("survivors", json!({"grant": "citizen"}), 1),
    ] {
        entries.insert(
            id.into(),
            json!({"source": "ruins", "effects": gives(kind, amount)}),
        );
    }
    entries.insert(
        "vineyard".into(),
        json!({
            "source": {"improvement": {"terrain": "plain", "rounds": 3, "only_on_deposit": true}},
            "effects": gives(json!({"yield": "gold"}), 1)
        }),
    );
    entries.insert(
        "wine".into(),
        json!({
            "source": {"resource": {"kind": "luxury", "improvement": "vineyard"}},
            "effects": gives(json!({"yield": "gold"}), 2)
        }),
    );
    entries.insert(
        "mount_etna".into(),
        json!({
            "source": {"natural_wonder": {"terrain": "mountain", "climates": ["temperate"]}},
            "effects": gives(json!({"yield": "food"}), 5)
        }),
    );
    let unlock = json!({"kind": {"unlock": "vineyard"}, "amount": {"flat": 1}});
    let taught = entries["canals"]["effects"].as_array_mut().unwrap();
    taught.push(unlock);
    rules.to_string()
}

fn world(seed: u64) -> Value {
    json!({
        "seed": seed,
        "map": {"columns": 24, "rows": 9, "tiles": [{"at": RUINS, "ruins": true}]},
        "city_center": {"food": 3, "production": 4}, "buildings": [],
        "settler": {"id": 1, "at": hex(23, 8)},
        "cities": [{"owner": 1, "at": hex(1, 6)}],
        "rivals": [{"actor": 2}],
        "units": [
            {"owner": 1, "id": SCOUT, "kind": "scout", "at": hex(4, 2)},
            {"owner": 2, "id": 1, "kind": "settler", "at": hex(12, 0)},
            {"owner": 2, "id": SCOUT, "kind": "scout", "at": hex(7, 2)}
        ]
    })
}

fn opened(world: &Value) -> Session {
    let world: WorldDefinition = serde_json::from_value(world.clone()).unwrap();
    Session::new(world, &rules()).unwrap()
}

fn give(game: &mut Session, actor: u32, order: Value) -> Result<Vec<Event>, Refusal> {
    let order: Order = serde_json::from_value(order).unwrap();
    let played = game.play(ActorId(actor), &order);
    played.map(|played| played.events)
}

fn walk(game: &mut Session, actor: u32, path: &[Hex]) -> Vec<Event> {
    let order = json!({"move": {"unit": SCOUT, "path": path}});
    give(game, actor, order).unwrap()
}

fn found(events: &[Event]) -> Vec<&str> {
    let finds = events.iter().filter_map(|event| match event {
        Event::SearchedRuins { find, .. } => Some(find.as_str()),
        _ => None,
    });
    finds.collect()
}

fn tile_mut(world: &mut Value, at: Hex, change: Value) {
    let mut tile = json!({"at": at});
    let fields = change.as_object().unwrap().clone();
    tile.as_object_mut().unwrap().extend(fields);
    world["map"]["tiles"].as_array_mut().unwrap().push(tile);
}

fn seeds_by_find() -> BTreeMap<String, u64> {
    let mut seeds = BTreeMap::new();
    for seed in 0..60 {
        let events = walk(&mut opened(&world(seed)), 1, &[RUINS]);
        let [find] = found(&events)[..] else {
            panic!("one find, not {events:?}")
        };
        seeds.entry(find.to_owned()).or_insert(seed);
    }
    seeds
}

fn stored(game: &Session) -> (i128, i128, i128, u32, usize) {
    let seen = game.world().observe();
    (
        seen.gold.hundredths(),
        seen.research.overflow.hundredths(),
        seen.cities[0].culture_stored.hundredths(),
        seen.cities[0].population,
        seen.map.tiles.len(),
    )
}

#[test]
fn each_find_pays_what_it_says_in_the_middle_of_a_move() {
    let seeds = seeds_by_find();
    assert!(seeds.keys().eq(FINDS), "{seeds:?}");
    for (find, &seed) in &seeds {
        let mut game = opened(&world(seed));
        let mut plain = world(seed);
        plain["map"]["tiles"] = json!([]);
        let mut without = opened(&plain);
        let path = [RUINS, hex(6, 2), hex(6, 1)];
        let events = walk(&mut game, 1, &path);
        assert_eq!(found(&events), [find]);
        assert!(found(&walk(&mut without, 1, &path)).is_empty());
        let scout = *game.world().map().unit(UnitId(SCOUT)).unwrap();
        assert_eq!(
            (scout.at, scout.movement.to_string().as_str()),
            (path[2], "1")
        );
        assert!(!game.world().map().tiles[&RUINS].tile.ruins);

        let (with, without) = (stored(&game), stored(&without));
        let gained = [with.0 - without.0, with.1 - without.1, with.2 - without.2];
        let (citizens, land) = (with.3 - without.3, with.4 - without.4);
        let expected = match find.as_str() {
            "hoard" => ([3000, 0, 0], 0),
            "tablets" => ([0, 1200, 0], 0),
            "relics" => ([0, 0, 1000], 0),
            "survivors" => ([0; 3], 1),
            _ => ([0; 3], 0),
        };
        assert_eq!((gained, citizens), expected, "{find}");
        assert_eq!(land > 0, find == "charts", "{find}: {land} hexes");

        let notices = game.notices().iter();
        let noted: Vec<_> = notices
            .filter(|notice| matches!(notice.kind, News::SearchedRuins(_)))
            .collect();
        assert_eq!(noted.len(), 1);
        assert_eq!(noted[0].at, RUINS);
        assert_eq!(noted[0].kind, News::SearchedRuins(find.clone()));
    }
}

#[test]
fn ruins_hold_only_what_their_finder_can_use() {
    let mut finds = BTreeSet::new();
    for seed in 0..60 {
        let mut world = world(seed);
        world["cities"] = json!([]);
        world["sources"] = json!([
            "furrows",
            "stone_cutting",
            "canals",
            "tallies",
            "metal_casting",
            "weights",
            "towpaths",
            "surveying"
        ]);
        let mut game = opened(&world);
        finds.extend(
            found(&walk(&mut game, 1, &[RUINS]))
                .iter()
                .map(|it| it.to_string()),
        );
    }
    assert!(finds.iter().eq(["charts", "hoard"]), "{finds:?}");
}

#[test]
fn a_second_visitor_remembers_the_ruins_until_it_looks_and_finds_nothing() {
    let mut game = opened(&world(1));
    let remembers = |game: &Session| game.world().map().tiles[&RUINS].tile.ruins;
    give(&mut game, 1, json!("end_turn")).unwrap();
    assert!(remembers(&game));
    walk(&mut game, 2, &[hex(8, 2), hex(9, 2)]);
    assert!(remembers(&game));
    give(&mut game, 2, json!("end_turn")).unwrap();
    assert_eq!(
        found(&walk(&mut game, 1, &[RUINS, hex(4, 2), hex(3, 2)])).len(),
        1
    );
    give(&mut game, 1, json!("end_turn")).unwrap();
    assert!(remembers(&game));
    walk(&mut game, 2, &[hex(8, 2), hex(7, 2)]);
    assert!(!remembers(&game));
    let events = walk(&mut game, 2, &[hex(6, 2), RUINS]);
    assert!(found(&events).is_empty(), "{events:?}");
}

fn charted(change: impl Fn(&mut Value)) -> Observation {
    let seed = seeds_by_find()["charts"];
    let mut world = world(seed);
    tile_mut(
        &mut world,
        hex(9, 4),
        json!({"terrain": "hill", "resource": "iron"}),
    );
    tile_mut(
        &mut world,
        hex(9, 1),
        json!({"terrain": "mountain", "wonder": "mount_etna"}),
    );
    tile_mut(&mut world, hex(8, 5), json!({"ruins": true}));
    world["map"]["rivers"] = json!([[hex(8, 4), hex(9, 4)]]);
    world["units"][2]["at"] = json!(hex(20, 0));
    change(&mut world);
    let mut game = opened(&world);
    assert_eq!(found(&walk(&mut game, 1, &[RUINS])), ["charts"]);
    game.world().observe()
}

#[test]
fn charts_show_the_land_and_its_finds_but_nothing_people_made() {
    let seen = charted(|_| {});
    let tile = |at| seen.map.tiles[&at].tile;
    assert_eq!(tile(hex(9, 4)).resource, Some(Resource::named("iron")));
    assert_eq!(
        tile(hex(9, 1)).wonder,
        Some(NaturalWonder::named("mount_etna"))
    );
    assert!(tile(hex(8, 5)).ruins);
    assert!(seen.map.rivers.contains(&[hex(8, 4), hex(9, 4)]));
    assert!(!seen.map.visible.contains(&hex(9, 4)));
    let mut reach = seen.map.size.hexes_within(RUINS, 5);
    assert!(reach.all(|at| seen.map.tiles.contains_key(&at)));

    let inhabited = charted(|world| {
        let cities = world["cities"].as_array_mut().unwrap();
        cities.push(json!({"owner": 2, "at": hex(8, 3)}));
        let farm = json!({"improvement": "farm", "road": "complete", "yields": {"food": 2}});
        tile_mut(world, hex(9, 3), farm);
        let tiles = world["map"]["tiles"].as_array_mut().unwrap();
        tiles[1]["improvement"] = json!("mine");
        tiles[1]["yields"] = json!({"production": 3});
    });
    assert_eq!(inhabited, seen);
}

#[test]
fn ruins_pay_once_across_saves_and_replays_and_a_forged_save_is_refused() {
    let mut world = world(1);
    tile_mut(&mut world, VINES, json!({"resource": "wine"}));
    let mut game = opened(&world);
    let start = game.world().position();
    assert!(
        serde_json::to_value(start)
            .unwrap()
            .get("searched_ruins")
            .is_none()
    );
    walk(&mut game, 1, &[RUINS, hex(4, 2)]);
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("finds.json");
    game.save(&path).unwrap();
    let mut loaded = Session::load(&path, &rules()).unwrap();
    assert_eq!(loaded.world().observe(), game.world().observe());
    assert_eq!(loaded.replay(&rules()).unwrap(), game.world().observe());
    assert!(found(&walk(&mut loaded, 1, &[RUINS])).is_empty());

    let good: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let seen = game.world().observe();
    let place = seen.map.tiles.keys().position(|&at| at == RUINS).unwrap();
    let memory = format!("/payload/position/actors/0/exploration/view/tiles/{place}/tile");
    let set = |save: &mut Value, at: &str, field: &str, value: Value| {
        save.pointer_mut(at).unwrap()[field] = value;
    };
    let position = "/payload/position";
    let farm_then_vineyard = ["farm", "vineyard"].map(|id| json!({"at": VINES, "improvement": id}));
    let forged: [(&str, Change); 6] = [
        ("listed twice", &|save| {
            set(save, position, "improvements", json!(farm_then_vineyard))
        }),
        ("wrong ruins", &|save| {
            set(save, position, "searched_ruins", json!([]))
        }),
        ("none were there", &|save| {
            set(save, position, "searched_ruins", json!([RUINS, hex(6, 2)]))
        }),
        ("wrong natural wonder", &|save| {
            set(save, &memory, "wonder", json!("mount_etna"))
        }),
        ("wrong resource", &|save| {
            set(save, &memory, "resource", json!("iron"))
        }),
        ("nobody has searched", &|save| {
            set(save, position, "searched_ruins", json!([]));
            set(save, &memory, "ruins", json!(true));
            let unit = "/payload/position/actors/0/exploration/view/units/1";
            set(save, unit, "at", json!(RUINS));
        }),
    ];
    for (problem, forge) in forged {
        let mut save = good.clone();
        forge(&mut save);
        save["checksum"] = json!(sim::fingerprint(&save["payload"]));
        fs::write(&path, save.to_string()).unwrap();
        let error = game.restore(&path, &rules()).unwrap_err();
        assert!(error.contains(problem), "{problem}: {error}");
        assert_eq!(game.world().observe(), seen);
    }
}

#[test]
fn a_road_learned_from_a_right_ends_the_memory_of_the_ruins_it_crosses() {
    let ruins = hex(10, 4);
    let paved = [hex(9, 4), hex(11, 4)].map(|at| json!({"at": at, "road": "complete"}));
    let mut tiles = paved.to_vec();
    tiles.push(json!({"at": ruins, "ruins": true}));
    let mut game = opened(&json!({
        "map": {"columns": 24, "rows": 9, "tiles": tiles},
        "city_center": {"food": 3, "production": 4}, "buildings": [],
        "settler": {"id": 1, "at": hex(23, 8)},
        "cities": [
            {"owner": 1, "at": hex(1, 6)},
            {"owner": 2, "at": hex(8, 4), "land": [ruins]},
            {"owner": 2, "at": hex(12, 4)}
        ],
        "rivals": [{"actor": 2, "sources": ["stone_cutting"]}],
        "units": [
            {"owner": 1, "id": SCOUT, "kind": "scout", "at": hex(10, 6)},
            {"owner": 2, "id": WORKER, "kind": "worker", "at": hex(10, 3)}
        ]
    }));
    walk(&mut game, 1, &[hex(10, 7), hex(10, 8)]);
    let remembered = |game: &Session| {
        let tile = game.world().observe().map.tiles[&ruins].tile;
        (tile.ruins, tile.road.is_some())
    };
    give(&mut game, 1, json!("end_turn")).unwrap();
    let enter = json!({"move": {"unit": WORKER, "path": [ruins]}});
    assert_eq!(found(&give(&mut game, 2, enter).unwrap()).len(), 1);
    for order in [
        json!("end_turn"),
        json!({"improve": {"worker": WORKER, "improvement": "road"}}),
        json!("end_turn"),
        json!("end_turn"),
    ] {
        if game.world().map().actor == ActorId(1) {
            assert_eq!(remembered(&game), (true, false));
            give(&mut game, 1, json!("end_turn")).unwrap();
        }
        give(&mut game, 2, order).unwrap();
    }
    give(&mut game, 1, json!("end_turn")).unwrap();
    let right = json!({"grant_passage": {"link": "8,4>9,4", "empire": 1}});
    give(&mut game, 2, right).unwrap();
    give(&mut game, 2, json!("end_turn")).unwrap();
    assert_eq!(remembered(&game), (false, true));
}

#[test]
fn nothing_shows_what_lies_out_of_sight() {
    let hidden = [hex(9, 6), hex(10, 6), hex(11, 5)];
    let bare = opened(&world(1));
    let mut world = world(1);
    tile_mut(&mut world, hidden[0], json!({"resource": "wine"}));
    tile_mut(&mut world, hidden[1], json!({"ruins": true}));
    let filled = opened(&world);
    assert_eq!(filled.world().observe(), bare.world().observe());
    let far = [bare, filled].map(|game| {
        let map = game.world().map().clone();
        let journeys = map.journeys(*map.unit(UnitId(SCOUT)).unwrap());
        hidden.map(|at| (journeys.route(at), journeys.is_uncertain(at)))
    });
    assert_eq!(far[0], far[1]);
}

fn vineyard(tile: Value) -> Session {
    let mut world = world(1);
    world["map"]["tiles"] = json!([]);
    tile_mut(&mut world, hex(2, 6), tile);
    world["sources"] = json!(["furrows", "canals"]);
    let units = world["units"].as_array_mut().unwrap();
    units.push(json!({"owner": 1, "id": WORKER, "kind": "worker", "at": hex(2, 6)}));
    opened(&world)
}

fn build(game: &mut Session, improvement: &str) -> Result<Yields, Refusal> {
    let order = json!({"improve": {"worker": WORKER, "improvement": improvement}});
    give(game, 1, order)?;
    let built = |game: &Session| game.world().map().tiles[&hex(2, 6)].tile;
    while built(game).improvement != Some(Improvement::named(improvement)) {
        give(game, 1, json!("end_turn")).unwrap();
        give(game, 2, json!("end_turn")).unwrap();
    }
    Ok(built(game).yields)
}

#[test]
fn the_right_improvement_replaces_a_farm_and_takes_its_yields_away() {
    let yields = |food, gold| Yields {
        food,
        gold,
        ..Yields::default()
    };
    let wine = json!({"resource": "wine", "yields": {"food": 1}});
    let mut game = vineyard(wine.clone());
    assert_eq!(build(&mut game, "farm"), Ok(yields(3, 0)));
    assert_eq!(
        build(&mut game, "farm"),
        Err(Refusal::AlreadyImproved(hex(2, 6)))
    );
    assert_eq!(build(&mut game, "vineyard"), Ok(yields(1, 3)));
    for improvement in ["farm", "vineyard"] {
        let refused = Err(Refusal::AlreadyImproved(hex(2, 6)));
        assert_eq!(build(&mut game, improvement), refused);
    }
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("finds-vineyard.json");
    game.save(&path).unwrap();
    let loaded = Session::load(&path, &rules()).unwrap();
    assert_eq!(loaded.world().observe(), game.world().observe());
    assert_eq!(loaded.replay(&rules()).unwrap(), game.world().observe());

    assert_eq!(build(&mut vineyard(wine), "vineyard"), Ok(yields(1, 3)));
    let mut farmed = vineyard(json!({
        "resource": "wine", "improvement": "farm", "yields": {"food": 3}
    }));
    assert_eq!(build(&mut farmed, "vineyard"), Ok(yields(1, 3)));
    let mut ordinary = vineyard(json!({"yields": {"food": 1}}));
    let refused = Err(Refusal::NoDeposit(hex(2, 6)));
    assert_eq!(build(&mut ordinary, "vineyard"), refused);
    let mut field = vineyard(json!({"resource": "wheat", "improvement": "farm"}));
    let refused = Err(Refusal::AlreadyImproved(hex(2, 6)));
    assert_eq!(build(&mut field, "vineyard"), refused);
}

#[test]
fn culture_claims_a_deposit_before_an_ordinary_field() {
    let mut world = world(1);
    world["city_center"] = json!({"food": 3, "culture": 8});
    tile_mut(&mut world, hex(1, 3), json!({"yields": {"food": 1}}));
    tile_mut(
        &mut world,
        hex(3, 6),
        json!({"yields": {"food": 1}, "resource": "wine"}),
    );
    tile_mut(&mut world, hex(3, 5), json!({"yields": {"food": 2}}));
    let mut game = opened(&world);
    let events = give(&mut game, 1, json!("end_turn")).unwrap();
    assert!(!events.is_empty());
    give(&mut game, 2, json!("end_turn")).unwrap();
    let land = game.world().observe().cities[0].territory.clone();
    assert!(land.contains(&hex(3, 6)), "{land:?}");
    assert!(!land.contains(&hex(3, 5)), "{land:?}");
}

fn decisions(change: impl Fn(&mut Value), rounds: u32) -> Vec<Decision> {
    let hexes = (0..24 * 9).map(|index| hex(index % 24, index / 24));
    let tiles = hexes.map(|at| json!({"at": at, "yields": {"food": 1, "production": 1}}));
    let mut world = json!({
        "map": {"columns": 24, "rows": 9, "tiles": tiles.collect::<Vec<_>>()},
        "city_center": {"food": 3, "production": 6, "science": 6}, "buildings": [],
        "settler": {"id": 1, "at": hex(23, 0)},
        "rivals": [{"actor": 2, "computer": true, "sources": ["furrows", "canals"]}],
        "units": []
    });
    change(&mut world);
    let world = serde_json::from_value(world).unwrap();
    let mut game = Session::new(world, &with_happiness(&rules())).unwrap();
    game.start_trace();
    for _ in 0..rounds {
        give(&mut game, 1, json!("end_turn")).unwrap();
    }
    let turns = game.take_trace().into_iter();
    turns.flat_map(|turn| turn.decisions).collect()
}

fn set_tile(world: &mut Value, at: Hex, field: &str, value: Value) {
    let index = usize::from(at.row) * 24 + usize::from(at.column);
    world["map"]["tiles"][index][field] = value;
}

#[test]
fn a_rival_settles_by_a_luxury_it_sees_and_ignores_one_it_does_not() {
    let settler = json!([{"owner": 2, "id": 1, "kind": "settler", "at": hex(8, 4)}]);
    let site = |luxury: Option<Hex>| {
        let decisions = decisions(
            |world| {
                world["units"] = settler.clone();
                world["cities"] = json!([{"owner": 2, "at": hex(8, 8)}]);
                if let Some(at) = luxury {
                    set_tile(world, at, "resource", json!("wine"));
                }
            },
            1,
        );
        let settling = decisions.into_iter().find(|it| it.goal == Goal::Settle);
        let best = settling.unwrap().options.into_iter().next().unwrap();
        (best.option, best.factors["happiness"])
    };
    let ordinary = site(None);
    assert_eq!(site(Some(hex(20, 1))), ordinary);
    let seen = hex(9, 5);
    let (chosen, prize) = site(Some(seen));
    assert!(prize > ordinary.1, "{chosen}: {prize}");
}

#[test]
fn a_rivals_scout_goes_to_ruins_before_more_unknown_land() {
    let scout = |ruins: Option<Hex>| {
        let decisions = decisions(
            |world| {
                world["units"] = json!([{"owner": 2, "id": 1, "kind": "scout", "at": hex(12, 4)}]);
                if let Some(at) = ruins {
                    set_tile(world, at, "ruins", json!(true));
                }
            },
            1,
        );
        decisions
            .into_iter()
            .find(|it| it.goal == Goal::Explore)
            .unwrap()
    };
    let beside = hex(11, 4);
    let decision = scout(Some(beside));
    assert_eq!(decision.options[0].option, beside.to_string());
    assert_eq!(decision.options[0].factors["ruins"], 20);
    assert_ne!(scout(None).options[0].option, beside.to_string());
}

#[test]
fn a_rival_replaces_a_farm_to_connect_its_first_wine_but_not_its_second() {
    let vineyards = |wines: &[Hex]| {
        let decisions = decisions(
            |world| {
                world["cities"] = json!([{"owner": 2, "at": hex(5, 4), "population": 6}]);
                world["units"] = json!([{"owner": 2, "id": 1, "kind": "worker", "at": hex(5, 4)}]);
                for &at in wines {
                    set_tile(world, at, "resource", json!("wine"));
                }
                for at in [
                    hex(4, 4),
                    hex(6, 4),
                    hex(4, 3),
                    hex(5, 3),
                    hex(4, 5),
                    hex(5, 5),
                ] {
                    set_tile(world, at, "improvement", json!("farm"));
                    set_tile(world, at, "yields", json!({"food": 3, "production": 1}));
                }
            },
            25,
        );
        let improved = decisions
            .into_iter()
            .filter_map(|decision| match decision.order {
                Order::Improve { improvement, .. } => Some(improvement.id()),
                _ => None,
            });
        improved.filter(|&id| id == "vineyard").count()
    };
    assert_eq!(vineyards(&[]), 0);
    assert_eq!(vineyards(&[hex(4, 4), hex(6, 4)]), 1);
}

#[test]
fn malformed_finds_name_their_field() {
    let changed = |id: &str, change: fn(&mut Value)| {
        let mut rules: Value = serde_json::from_str(&rules()).unwrap();
        change(&mut rules["entries"][id]);
        Content::load(&rules.to_string()).unwrap_err()
    };
    let wine = "entries.wine.source.resource.found";
    for (problem, error) in [
        (
            "entries.mount_etna.source.natural_wonder.terrain: a unit could enter it".to_owned(),
            changed("mount_etna", |it| {
                it["source"]["natural_wonder"]["terrain"] = json!("hill")
            }),
        ),
        (
            "entries.mount_etna.source.natural_wonder.climates: it needs a climate".to_owned(),
            changed("mount_etna", |it| {
                it["source"]["natural_wonder"]["climates"] = json!([])
            }),
        ),
        (
            "entries.mount_etna.effects: a natural wonder needs a yield".to_owned(),
            changed("mount_etna", |it| it["effects"] = json!([])),
        ),
        (
            format!("{wine}.climates: it needs a climate"),
            changed("wine", |it| {
                it["source"]["resource"]["found"] = json!({"climates": [], "deposits": 3})
            }),
        ),
        (
            format!("{wine}.deposits: a world holds at least two"),
            changed("wine", |it| {
                it["source"]["resource"]["found"] = json!({"climates": ["cold"], "deposits": 1})
            }),
        ),
        (
            "entries.iron.source.resource.found.feature: only a plain can have one".to_owned(),
            changed("iron", |it| {
                it["source"]["resource"]["found"] =
                    json!({"climates": ["cold"], "feature": "marsh", "deposits": 3})
            }),
        ),
        (
            "entries.relics.effects[0]: ruins hold".to_owned(),
            changed("relics", |it| {
                it["effects"][0]["kind"] = json!({"pay": "food"})
            }),
        ),
        (
            "entries.relics.effects: ruins hold one thing".to_owned(),
            changed("relics", |it| it["effects"] = json!([])),
        ),
        (
            "entries: some ruins must hold gold".to_owned(),
            changed("hoard", |it| it["effects"][0]["kind"] = json!("chart")),
        ),
        (
            "entries.workshop.effects[1].kind: only ruins hold this".to_owned(),
            changed("workshop", |it| {
                it["effects"][1]["kind"] = json!({"grant": "citizen"})
            }),
        ),
    ] {
        assert!(error.contains(&problem), "{problem}: {error}");
    }

    let shipped = include_str!("../../../content/rules.json");
    let scenario = |change: &dyn Fn(&mut Value)| {
        let mut world = world(1);
        world["map"]["tiles"] = json!([]);
        change(&mut world);
        serde_json::from_value::<WorldDefinition>(world).map(|it| Session::new(it, shipped))
    };
    let refused: [(&str, Change); 7] = [
        ("map.tiles[0].wonder", &|world| {
            tile_mut(
                world,
                RUINS,
                json!({"terrain": "coast", "wonder": "mount_etna"}),
            )
        }),
        ("map.tiles[0].wonder", &|world| {
            tile_mut(
                world,
                RUINS,
                json!({"terrain": "mountain", "wonder": "atlantis"}),
            )
        }),
        ("map.tiles[0].ruins", &|world| {
            tile_mut(world, RUINS, json!({"terrain": "coast", "ruins": true}))
        }),
        ("map.tiles[0].ruins", &|world| {
            tile_mut(world, RUINS, json!({"resource": "wheat", "ruins": true}))
        }),
        ("cities[0].at", &|world| {
            tile_mut(world, hex(1, 6), json!({"ruins": true}))
        }),
        ("settler.at", &|world| {
            tile_mut(world, hex(23, 8), json!({"ruins": true}))
        }),
        ("units[0].at", &|world| {
            tile_mut(world, hex(4, 2), json!({"ruins": true}))
        }),
    ];
    for (field, change) in refused {
        let Err(error) = scenario(change).unwrap() else {
            panic!("accepted a bad {field}")
        };
        assert!(error.to_string().contains(field), "{field}: {error}");
    }
    let mut nothing = json!({"world": world(1), "steps": ["observe"]});
    nothing["world"]["rivals"] = json!([]);
    nothing["world"]["units"] = json!([]);
    let output = run_text("ruins-without-finds", &nothing.to_string());
    assert_rejected("map.tiles[0].ruins", output);
}
