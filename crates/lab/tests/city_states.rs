#[allow(dead_code)]
mod common;

use common::RULES;
use serde_json::{Value, json};
use session::Session;
use sim::{ActorId, CityId, Connection, LinkChange, Order, PassageRight, WorldDefinition};

const HUMAN: ActorId = ActorId(1);
const NEIGHBOR: ActorId = ActorId(9);

fn rules() -> Value {
    let mut rules: Value = serde_json::from_str(RULES).unwrap();
    for (id, name) in [("haven", "Haven"), ("harbor", "Harbor")] {
        rules["entries"][id] = json!({
            "source": {"city_state": {"name": name, "sources": ["made up for this test"]}},
            "effects": []
        });
    }
    rules
}

fn road_through(owner: Value) -> Value {
    let at = |column: u16| json!({"column": column, "row": 1});
    let road = (2..=10).map(|column| json!({"at": at(column), "road": "complete"}));
    let mut world = json!({
        "map": {"columns": 13, "rows": 3, "tiles": road.collect::<Vec<_>>()},
        "city_center": {"food": 3, "production": 2, "science": 2},
        "buildings": [],
        "settler": {"id": 1, "at": {"column": 12, "row": 0}},
        "units": [{"owner": 1, "id": 2, "kind": "scout", "at": {"column": 6, "row": 0}}],
        "cities": [
            {"owner": 1, "at": at(1), "population": 6},
            {"owner": 1, "at": at(11)},
            {"owner": 9, "at": at(6), "population": 6}
        ]
    });
    for (field, value) in owner.as_object().unwrap() {
        world[field] = value.clone();
    }
    world
}

fn a_city_state() -> Value {
    road_through(json!({"city_states": [{"actor": 9, "identity": "haven"}]}))
}

fn open(world: Value) -> Result<Session, String> {
    let definition: WorldDefinition = serde_json::from_value(world).map_err(|e| e.to_string())?;
    Session::new(definition, &rules().to_string())
}

#[test]
fn a_city_state_keeps_to_one_city_named_after_it() {
    let mut game = open(a_city_state()).unwrap();
    game.play(HUMAN, &Order::EndTurn).unwrap();
    let world = game.world();
    let seen = world.observe();
    assert_eq!((seen.map.actor, seen.round), (NEIGHBOR, 1));
    assert_eq!(seen.cities[0].name, "Haven");
    assert_eq!(seen.city_states[&NEIGHBOR], "haven");
    assert_eq!(world.rulebook().city_state_name("haven"), Some("Haven"));
    let settler = Order::SetProduction {
        city: CityId(1),
        queue: vec!["settler".into()],
    };
    let refused = game.play(NEIGHBOR, &settler).unwrap_err();
    assert_eq!(refused.to_string(), "a city-state keeps to one city");
    let mut offered = world_offers(&game);
    assert!(!offered.contains(&"settler".to_owned()));

    game.play(NEIGHBOR, &Order::EndTurn).unwrap();
    assert_eq!((game.world().map().actor, game.world().round()), (HUMAN, 2));
    offered = world_offers(&game);
    assert!(offered.contains(&"settler".to_owned()));
}

fn world_offers(game: &Session) -> Vec<String> {
    let seen = game.world().observe();
    let book = game.world().rulebook();
    let products = book.products(&seen.cities[0], &seen.effects);
    products.map(|product| product.id.to_owned()).collect()
}

#[test]
fn meeting_a_city_state_does_not_make_research_cheaper() {
    let game = open(a_city_state()).unwrap();
    let seen = game.world().observe();
    assert!(game.world().met().contains(&NEIGHBOR));
    assert!(seen.discoveries.is_empty());
    assert_eq!(seen.civilizations.keys().collect::<Vec<_>>(), [&HUMAN]);
    assert_eq!(seen.city_states[&NEIGHBOR], "haven");

    let rival = open(road_through(json!({"rivals": [{"actor": 9}]}))).unwrap();
    let seen = rival.world().observe();
    assert!(seen.discoveries.contains_key(&NEIGHBOR) && seen.city_states.is_empty());
}

#[test]
fn a_road_through_a_city_state_is_open_to_everyone() {
    let reaches = |world: Value| {
        let game = open(world).unwrap();
        let seen = game.world().observe();
        matches!(seen.cities[1].connection, Connection::Connected(_))
    };
    assert!(reaches(a_city_state()));
    assert!(!reaches(road_through(json!({"rivals": [{"actor": 9}]}))));

    let game = open(a_city_state()).unwrap();
    let world = game.world();
    let seen = world.observe();
    let theirs = |known: &&sim::KnownLink| known.link.controller == Some(NEIGHBOR);
    let known = seen.links.iter().find(theirs).unwrap();
    assert!(known.permitted && !seen.may_close(NEIGHBOR));
    let close = LinkChange::Passage(false);
    let after = seen.preview_link(world.rulebook(), known.link.id, close);
    assert_eq!(after.unwrap(), []);
    let settled = world.preview_settlement();
    assert!(settled.cities[1].connection.pays());

    let mut granted = a_city_state();
    granted["passage_rights"] = json!([{"link": known.link.id, "empire": 1}]);
    let refused = open(granted).err().unwrap();
    assert!(
        refused.contains("a city-state controls it, so anyone may use it"),
        "{refused}"
    );

    let link = known.link.id;
    let mut game = game;
    game.play(HUMAN, &Order::EndTurn).unwrap();
    let grant = Order::GrantPassage(PassageRight {
        link,
        empire: HUMAN,
        until: None,
    });
    let refused = game.play(NEIGHBOR, &grant).unwrap_err();
    let expected = format!("link {link} belongs to a city-state, so it is open to everyone");
    assert_eq!(refused.to_string(), expected);
}

#[test]
fn a_malformed_city_state_names_its_field() {
    let haven = json!({"actor": 9, "identity": "haven"});
    let changed = |field: &str, value: Value| {
        let mut state = haven.clone();
        state[field] = value;
        road_through(json!({"city_states": [state]}))
    };
    let mut two_cities = a_city_state();
    two_cities["cities"][1]["owner"] = json!(9);
    let mut settling = a_city_state();
    settling["units"] =
        json!([{"owner": 9, "id": 1, "kind": "settler", "at": {"column": 6, "row": 2}}]);
    let with_rival = json!({"rivals": [{"actor": 9}], "city_states": [haven]});
    for (field, world) in [
        (
            "city_states[0].identity: unknown city-state",
            changed("identity", json!("egypt")),
        ),
        (
            "city_states[0].actor: a city-state needs exactly one city",
            changed("actor", json!(8)),
        ),
        (
            "city_states[0].actor: a city-state needs exactly one city",
            two_cities,
        ),
        (
            "city_states[0].actor: duplicate actor",
            road_through(with_rival),
        ),
        (
            "city_states[1].identity: \"haven\" is listed twice",
            road_through(json!({"city_states": [haven, {"actor": 8, "identity": "haven"}]})),
        ),
        ("units[0].kind: a city-state keeps to one city", settling),
        ("sources[0]: \"haven\" cannot be acquired", {
            let mut world = a_city_state();
            world["sources"] = json!(["haven"]);
            world
        }),
    ] {
        let error = open(world).err().unwrap();
        assert!(error.contains(field), "{error:?} does not say {field:?}");
    }
}

#[test]
fn a_malformed_identity_names_its_entry() {
    for (field, value, problem) in [
        ("name", json!("Harbor"), "listed twice"),
        ("name", json!("Memphis"), "listed twice"),
        ("name", json!("New Haven"), "kept for a list that runs out"),
        ("name", json!(" "), "missing"),
        ("sources", json!([]), "needs a source"),
    ] {
        let mut rules = rules();
        rules["entries"]["haven"]["source"]["city_state"][field] = value;
        let error = sim::Content::load(&rules.to_string()).err().unwrap();
        assert!(
            error.contains("source.city_state") && error.contains(problem),
            "{error}"
        );
    }
}
