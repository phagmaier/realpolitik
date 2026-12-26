#[allow(dead_code)]
mod common;

use std::fs;
use std::path::Path;

use common::{RULES, assert_rejected, lab_with, run_text};
use rivals::Goal;
use serde_json::{Value, json};
use session::Session;
use sim::{
    ActorId, CityId, Content, Event, Hex, Order, Refusal, Resource, Settlement, Stock, UnitKind,
    WorldDefinition,
};

const CAPITAL: CityId = CityId(1);
const WORKER: u32 = 2;
const DEPOSIT: Hex = Hex { column: 1, row: 2 };

fn at(hex: Hex) -> Value {
    json!(hex)
}

fn ground(terrain: &str, resource: &str) -> Value {
    json!({
        "map": {"columns": 9, "rows": 5, "tiles": [
            {"at": at(DEPOSIT), "terrain": terrain, "yields": {"production": 1},
                "resource": resource}
        ]},
        "city_center": {"food": 2, "production": 10}, "buildings": [],
        "sources": ["furrows", "stone_cutting"],
        "settler": {"id": 1, "at": {"column": 5, "row": 0}},
        "cities": [{"owner": 1, "at": {"column": 2, "row": 2}}],
        "units": [{"owner": 1, "id": WORKER, "kind": "worker", "at": at(DEPOSIT)}]
    })
}

fn opened(world: &Value) -> Session {
    let world: WorldDefinition = serde_json::from_value(world.clone()).unwrap();
    Session::new(world, RULES).unwrap()
}

fn give(game: &mut Session, order: Value) -> Result<Vec<Event>, Refusal> {
    let order: Order = serde_json::from_value(order).unwrap();
    game.play(ActorId(1), &order).map(|played| played.events)
}

fn end_turn(game: &mut Session) -> Settlement {
    match give(game, json!("end_turn")).unwrap().pop() {
        Some(Event::Settled(settlement)) => settlement,
        other => panic!("expected a settlement, got {other:?}"),
    }
}

fn build(game: &mut Session, improvement: &str) {
    give(
        game,
        json!({"improve": {"worker": WORKER, "improvement": improvement}}),
    )
    .unwrap();
}

fn supply(game: &Session, resource: &str) -> Option<u32> {
    let city = game.world().inspect_city(CAPITAL).unwrap();
    let stock = city.resources.get(&Resource::named(resource));
    stock.map(|stock| stock.supply)
}

#[test]
fn the_right_improvement_adds_the_yields_and_the_supply_of_a_deposit() {
    for (terrain, resource, improvement, yields, supplied) in [
        ("plain", "wheat", "farm", [3, 1, 0], None),
        ("hill", "silver", "mine", [0, 3, 2], Some(1)),
        ("hill", "iron", "mine", [0, 4, 0], Some(1)),
    ] {
        let mut game = opened(&ground(terrain, resource));
        build(&mut game, improvement);
        while !game.world().map().tiles[&DEPOSIT]
            .tile
            .improvement
            .is_some()
        {
            assert_eq!(supply(&game, resource), None, "{resource}");
            end_turn(&mut game);
        }
        let tile = game.world().map().tiles[&DEPOSIT].tile.yields;
        assert_eq!([tile.food, tile.production, tile.gold], yields);
        assert_eq!(supply(&game, resource), supplied, "{resource}");
        let replayed = game.replay(RULES).unwrap();
        assert_eq!(replayed, game.world().observe());
    }
}

#[test]
fn a_deposit_outside_the_empires_land_supplies_nobody() {
    let mut world = ground("hill", "iron");
    world["map"]["tiles"][0]["improvement"] = json!("mine");
    assert_eq!(supply(&opened(&world), "iron"), Some(1));
    world["cities"][0]["at"] = json!({"column": 4, "row": 2});
    let mut game = opened(&world);
    assert_eq!(supply(&game, "iron"), None);
    let soldier = json!({"set_production": {"city": 1, "queue": ["swordsman"]}});
    let refused = Err(Refusal::NoResource(Resource::named("iron")));
    assert_eq!(give(&mut game, soldier), refused);
}

#[test]
fn a_city_on_a_deposit_uses_it_once_the_empire_can_build_its_improvement() {
    let mut world = ground("hill", "iron");
    world["cities"][0]["at"] = at(DEPOSIT);
    assert_eq!(supply(&opened(&world), "iron"), Some(1));
    world["sources"] = json!(["furrows"]);
    let game = opened(&world);
    assert_eq!(supply(&game, "iron"), None);
    let center = game.world().inspect_city(CAPITAL).unwrap().output;
    assert_eq!(center.production.hundredths(), 1000);
}

#[test]
fn a_soldier_is_placed_although_civilians_wait_for_room() {
    let mut world = ground("hill", "iron");
    world["map"]["tiles"][0]["improvement"] = json!("mine");
    let open = [(1, 2), (2, 2)].map(|(column, row)| Hex { column, row });
    let tiles = world["map"]["tiles"].as_array_mut().unwrap();
    for index in 0..9 * 5 {
        let hex = Hex {
            column: index % 9,
            row: index / 9,
        };
        if !open.contains(&hex) {
            tiles.push(json!({"at": at(hex), "terrain": "coast"}));
        }
    }
    world["settler"]["at"] = at(open[1]);
    world["cities"][0]["buildings"] = json!(["workshop"]);
    let mut game = opened(&world);
    assert_eq!(game.world().pending().len(), 1);
    let queue = json!({"set_production": {"city": 1, "queue": ["worker", "swordsman"]}});
    give(&mut game, queue).unwrap();
    let spawned: Vec<_> = (0..5).flat_map(|_| end_turn(&mut game).spawned).collect();
    let kinds: Vec<_> = spawned.iter().map(|unit| unit.kind).collect();
    assert_eq!(kinds, [UnitKind::Swordsman]);
    let waiting = game.world().pending().iter();
    let waiting: Vec<_> = waiting.map(|it| (it.kind, it.count)).collect();
    assert_eq!(waiting, [(UnitKind::Worker, 1); 2]);
}

#[test]
fn a_finished_unit_without_room_still_occupies_its_iron() {
    let mut world = ground("hill", "iron");
    world["map"]["tiles"][0]["improvement"] = json!("mine");
    let center = Hex { column: 2, row: 2 };
    let tiles = world["map"]["tiles"].as_array_mut().unwrap();
    for index in 0..9 * 5 {
        let hex = Hex {
            column: index % 9,
            row: index / 9,
        };
        if ![DEPOSIT, center].contains(&hex) {
            tiles.push(json!({"at": at(hex), "terrain": "coast"}));
        }
    }
    world["settler"]["at"] = at(center);
    let units = world["units"].as_array_mut().unwrap();
    for (id, hex) in [(3, center), (4, DEPOSIT)] {
        units.push(json!({"owner": 1, "id": id, "kind": "warrior", "at": at(hex)}));
    }
    let mut game = opened(&world);
    let soldier = json!({"set_production": {"city": 1, "queue": ["swordsman"]}});
    give(&mut game, soldier.clone()).unwrap();
    for _ in 0..4 {
        assert_eq!(end_turn(&mut game).spawned, []);
    }
    assert_eq!(game.world().pending()[0].kind, UnitKind::Swordsman);
    let iron = Resource::named("iron");
    let stock = game.world().inspect_city(CAPITAL).unwrap().resources[&iron];
    let taken = Stock {
        supply: 1,
        used: 1,
        spare: 0,
        short: 0,
    };
    assert_eq!(stock, taken);
    assert_eq!(give(&mut game, soldier), Err(Refusal::NoResource(iron)));
}

#[test]
fn a_rival_improves_the_richer_field_and_trains_no_soldiers() {
    let hex = |column: u16, row: u16| json!({"column": column, "row": row});
    let tiles = (0..11 * 7).map(|index| {
        let (column, row) = (index % 11, index / 11);
        let mut tile = json!({"at": hex(column, row), "yields": {"food": 1, "production": 1}});
        if (column, row) == (6, 3) {
            tile["resource"] = json!("wheat");
        }
        if (column, row) == (4, 3) {
            tile["terrain"] = json!("hill");
            tile["improvement"] = json!("mine");
            tile["resource"] = json!("iron");
        }
        tile
    });
    let world = json!({
        "map": {"columns": 11, "rows": 7, "tiles": tiles.collect::<Vec<_>>()},
        "city_center": {"food": 3, "production": 6}, "buildings": [],
        "settler": {"id": 1, "at": hex(0, 0)},
        "rivals": [{"actor": 2, "computer": true, "sources": ["furrows", "stone_cutting"]}],
        "cities": [{"owner": 2, "at": hex(5, 3)}],
        "units": [{"owner": 2, "id": 1, "kind": "worker", "at": hex(5, 3)}]
    });
    let mut game = opened(&world);
    game.start_trace();
    for _ in 0..40 {
        end_turn(&mut game);
    }
    let decisions = game.take_trace().into_iter();
    let decisions: Vec<_> = decisions.flat_map(|turn| turn.decisions).collect();
    let improved = decisions
        .iter()
        .find(|decision| decision.goal == Goal::Improve)
        .unwrap();
    assert_eq!(
        improved.options[0].option,
        format!("farm at {}", Hex { column: 6, row: 3 })
    );
    let produced = decisions
        .iter()
        .filter(|decision| decision.goal == Goal::Produce);
    let mut considered = 0;
    for decision in produced {
        assert!(
            decision
                .options
                .iter()
                .all(|option| option.option != "swordsman")
        );
        considered += 1;
    }
    assert!(considered > 0);
}

#[test]
fn malformed_resources_name_their_field() {
    let entry = |id: &str, change: fn(&mut Value)| {
        let mut rules: Value = serde_json::from_str(RULES).unwrap();
        change(&mut rules["entries"][id]);
        Content::load(&rules.to_string()).unwrap_err()
    };
    for (problem, error) in [
        (
            "entries.iron.source.resource.improvement: no improvement \"quarry\"",
            entry("iron", |iron| {
                iron["source"]["resource"]["improvement"] = json!("quarry")
            }),
        ),
        (
            "entries.iron.source.resource.kind",
            entry("iron", |iron| {
                iron["source"]["resource"]["kind"] = json!("rare")
            }),
        ),
        (
            "entries.wheat.effects: a bonus resource needs a yield",
            entry("wheat", |wheat| wheat["effects"] = json!([])),
        ),
        (
            "entries.silver.effects[0]: improvements and resources need",
            entry("silver", |silver| {
                silver["effects"][0]["amount"] = json!({"percent": 10})
            }),
        ),
        (
            "entries.swordsman.source.training.needs: no strategic resource \"silver\"",
            entry("swordsman", |swordsman| {
                swordsman["source"]["training"]["needs"] = json!("silver")
            }),
        ),
        (
            "entries.worker.source.training.unit: another entry trains it",
            entry("worker", |worker| {
                worker["source"]["training"]["unit"] = json!("swordsman")
            }),
        ),
        (
            "entries.worker.source.training.needs: a unit that effects grant cannot need",
            entry("worker", |worker| {
                worker["source"]["training"]["needs"] = json!("iron")
            }),
        ),
    ] {
        assert!(error.contains(problem), "{error}");
    }

    let scenario = |terrain: &str, resource: &str| {
        json!({"world": ground(terrain, resource), "steps": ["observe"]}).to_string()
    };
    for (terrain, resource) in [("hill", "mithril"), ("plain", "iron"), ("hill", "wheat")] {
        let name = format!("resources-{terrain}-{resource}");
        let output = run_text(&name, &scenario(terrain, resource));
        assert_rejected("map.tiles[0].resource", output);
    }
    let shipped = concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/rules.json");
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join("resources-shipped.json");
    fs::write(&file, scenario("hill", "iron")).unwrap();
    let mut lab = lab_with(Path::new(shipped));
    assert!(lab.arg("run").arg(file).status().unwrap().success());
}

#[test]
fn a_save_with_impossible_resources_leaves_the_live_game_alone() {
    let mut world = ground("hill", "iron");
    world["map"]["tiles"][0]["improvement"] = json!("mine");
    let mut game = opened(&world);
    let soldier = json!({"set_production": {"city": 1, "queue": ["swordsman"]}});
    give(&mut game, soldier).unwrap();
    while end_turn(&mut game).spawned.is_empty() {}
    let save = Path::new(env!("CARGO_TARGET_TMPDIR")).join("resources-save.json");
    game.save(&save).unwrap();
    let good: Value = serde_json::from_slice(&fs::read(&save).unwrap()).unwrap();
    let view = "/payload/position/actors/0/exploration/view";
    let live = game.world().observe();
    let soldier = good.pointer(&format!("{view}/units/2")).unwrap();
    assert_eq!(soldier["supplied_by"], 1);
    let deposit = live.map.tiles.keys().position(|&hex| hex == DEPOSIT);
    let deposit = deposit.unwrap();
    for (field, value, problem) in [
        (
            format!("{view}/units/2/supplied_by"),
            json!(2),
            "saved unit",
        ),
        (
            format!("{view}/units/2/supplied_by"),
            json!(null),
            "saved unit",
        ),
        (
            format!("{view}/units/2/kind"),
            json!("warrior"),
            "saved unit",
        ),
        (
            format!("{view}/tiles/{deposit}/tile/resource"),
            json!("silver"),
            "saved memory",
        ),
        (
            "/payload/position/actors/0/empire/civilians/pending".into(),
            json!([{"at": at(DEPOSIT), "kind": "swordsman", "count": 1}]),
            "saved delivery",
        ),
        (
            "/payload/position/actors/0/empire/civilians/pending".into(),
            json!([{"at": at(DEPOSIT), "kind": "swordsman", "count": 2, "supplied_by": 1}]),
            "saved delivery",
        ),
        (
            "/payload/position/actors/0/empire/civilians/pending".into(),
            json!([{"at": at(DEPOSIT), "kind": "scout", "count": 1}]),
            "saved delivery",
        ),
    ] {
        let mut bad = good.clone();
        *bad.pointer_mut(&field)
            .unwrap_or_else(|| panic!("no {field}")) = value;
        bad["checksum"] = json!(sim::fingerprint(&bad["payload"]));
        fs::write(&save, bad.to_string()).unwrap();
        let error = game.restore(&save, RULES).unwrap_err();
        assert!(error.contains(problem), "{field}: {error}");
        assert_eq!(game.world().observe(), live);
    }
}
