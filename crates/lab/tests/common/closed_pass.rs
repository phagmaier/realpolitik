use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::{Value, json};
use session::Session;
use sim::{
    ActorId, CityId, CityView, Event, Hex, LinkChange, LinkId, Order, Refusal, Settlement,
    WorldDefinition,
};

use super::RULES;

pub const A: CityId = CityId(1);
pub const B: CityId = CityId(2);
pub const RIVAL: ActorId = ActorId(2);
pub const PASS: &str = "5,2>4,2";
pub const PASS_ROUTE: [&str; 5] = ["2,2>3,2", "4,2>3,2", PASS, "6,2>5,2", "7,2>6,2"];
pub const BYPASS_ROUTE: [&str; 3] = ["1,3>2,4", "2,4>1,3", "8,2>8,3"];
pub const HIDDEN_ROUTE: [&str; 3] = ["2,2>3,2", "4,2>3,2", "9,2>8,2"];
pub const GAP: Hex = Hex { column: 5, row: 4 };
pub const HIDDEN: Hex = Hex { column: 6, row: 2 };
pub const LOOKOUT: Hex = Hex { column: 6, row: 4 };

pub fn fixture_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/closed-pass.json")
}

pub fn fixture() -> Value {
    serde_json::from_str(&fs::read_to_string(fixture_path()).unwrap()).unwrap()
}

pub fn path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("passage-{name}.json"))
}

pub fn opened(world: &Value) -> Session {
    let world: WorldDefinition = serde_json::from_value(world.clone()).unwrap();
    Session::new(world, RULES).unwrap()
}

pub fn give(game: &mut Session, order: &Value) -> Result<Vec<Event>, Refusal> {
    let order: Order = serde_json::from_value(order.clone()).unwrap();
    let actor = game.world().map().actor;
    game.play(actor, &order).map(|committed| committed.events)
}

pub fn end_turn(game: &mut Session) -> Settlement {
    match give(game, &json!("end_turn")).unwrap().pop() {
        Some(Event::Settled(settlement)) => settlement,
        other => panic!("expected a settlement, got {other:?}"),
    }
}

pub fn next_round(game: &mut Session, rival_orders: &[Value]) -> Settlement {
    end_turn(game);
    for order in rival_orders {
        give(game, order).unwrap();
    }
    end_turn(game)
}

pub fn withdraw() -> Value {
    json!({"withdraw_passage": {"link": PASS, "empire": 1}})
}

pub fn grant() -> Value {
    json!({"grant_passage": {"link": PASS, "empire": 1}})
}

pub fn link(id: &str) -> LinkId {
    id.parse().unwrap()
}

pub fn tile_of(world: &mut Value, at: Hex) -> &mut Value {
    let tiles = world["map"]["tiles"].as_array_mut().unwrap();
    let index = tiles.iter().position(|tile| tile["at"] == json!(at));
    let index = index.unwrap_or_else(|| {
        tiles.push(json!({"at": at}));
        tiles.len() - 1
    });
    &mut tiles[index]
}

pub fn with_bypass() -> Value {
    let mut world = fixture()["world"].clone();
    tile_of(&mut world, GAP)["road"] = json!("complete");
    world
}

pub fn edited(game: &Session, change: impl FnOnce(&mut Value)) -> Session {
    edited_under(RULES, game, change).unwrap()
}

pub fn edited_under(
    rules: &str,
    game: &Session,
    change: impl FnOnce(&mut Value),
) -> Result<Session, String> {
    static SAVES: AtomicU32 = AtomicU32::new(0);
    let number = SAVES.fetch_add(1, Ordering::Relaxed);
    let save = path(&format!("edited-{}-{number}", std::process::id()));
    game.save(&save).unwrap();
    let mut data: Value = serde_json::from_slice(&fs::read(&save).unwrap()).unwrap();
    change(&mut data["payload"]["position"]);
    data["checksum"] = json!(sim::fingerprint(&data["payload"]));
    fs::write(&save, data.to_string()).unwrap();
    let loaded = Session::load(&save, rules);
    fs::remove_file(&save).unwrap();
    loaded
}

pub fn with_road(game: &Session, at: Hex, condition: &str) -> Session {
    edited(game, |position| {
        let roads = position["roads"].as_array_mut().unwrap();
        roads.retain(|road| road["at"] != json!(at));
        roads.push(json!({"at": at, "condition": condition}));
    })
}

pub fn over_the_pass() -> Value {
    connected(10, &PASS_ROUTE)
}

pub fn over_the_bypass() -> Value {
    connected(12, &BYPASS_ROUTE)
}

pub fn cut_off_by(link: &str) -> Value {
    isolated(2, &[link])
}

pub fn preview(game: &Session, id: &str, change: LinkChange) -> Result<Vec<CityView>, Refusal> {
    let world = game.world();
    world
        .observe()
        .preview_link(world.rulebook(), link(id), change)
}

pub fn connection(game: &Session) -> Value {
    json!(game.world().inspect_city(B).unwrap().connection)
}

pub fn connected(cost: u32, links: &[&str]) -> Value {
    json!({"connected": {"cost": cost, "links": links}})
}

pub fn isolated(unhappy: u32, blocked_by: &[&str]) -> Value {
    json!({"isolated": {"unhappy": unhappy, "blocked_by": blocked_by}})
}

pub fn with_the_pass_out_of_sight() -> Value {
    let mut world = fixture()["world"].clone();
    world["map"]["columns"] = json!(13);
    world["map"]["rows"] = json!(9);
    let tiles = world["map"]["tiles"].as_array_mut().unwrap();
    tiles.retain(|tile| tile["at"]["row"] != 4 && tile["terrain"] != "mountain");
    for tile in tiles {
        if tile["at"]["row"] != 2 {
            tile.as_object_mut().unwrap().remove("road");
        }
        let column = tile["at"]["column"].as_u64().unwrap();
        if column >= 6 {
            tile["at"]["column"] = json!(column + 2);
        }
    }
    for column in [6, 7] {
        tile_of(&mut world, Hex { column, row: 2 })["road"] = json!("complete");
    }
    world["cities"][1]["at"] = json!({"column": 10, "row": 2});
    world["cities"][2]["at"] = json!({"column": 6, "row": 0});
    world["cities"][2]["land"] = json!([HIDDEN]);
    world["units"] = json!([]);
    world["passage_rights"] = json!([]);
    world
}

pub fn hidden_road(scout: Hex) -> Value {
    let mut world = with_the_pass_out_of_sight();
    world["cities"].as_array_mut().unwrap().pop();
    world["units"] = json!([
        {"owner": 1, "id": 2, "kind": "scout", "at": scout},
        {"owner": 2, "id": 1, "kind": "warrior", "at": {"column": 12, "row": 8}}
    ]);
    world
}

pub fn walk(rows: [u16; 3]) -> Value {
    let path = rows.map(|row| Hex { column: 6, row });
    json!({"move": {"unit": 2, "path": path}})
}
