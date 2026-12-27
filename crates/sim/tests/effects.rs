use serde::Deserialize;
use serde_json::{Value, json};
use sim::{
    CityId, Content, Effects, Event, Improvement, Ledger, Order, Situation, UnitId, World,
    WorldDefinition, Yields,
};

const CONTENT: &str = include_str!("../../../scenarios/rules/first-cities.json");
const CITY: CityId = CityId(1);
const SOURCES: [&str; 5] = [
    "worked_tiles",
    "workshop",
    "metal_casting",
    "guild_charter",
    "golden_age",
];

fn at(city: CityId, round: u32) -> Situation {
    Situation {
        city,
        round,
        population: 1,
        connected: false,
        celebrating: false,
    }
}

fn example(content: &Content, order: &[&str]) -> (Effects, Ledger) {
    let mut effects = Effects::default();
    let mut tiles = Vec::new();
    for &id in order {
        if id == "worked_tiles" {
            let mine = Yields {
                production: 5,
                ..Yields::default()
            };
            tiles.extend([(mine, Some(Improvement::named("mine"))); 2]);
        } else {
            let location = (id == "workshop").then_some(CITY);
            effects.acquire(content, id, location, 1).unwrap();
        }
    }
    let ledger = effects.ledger(content, at(CITY, 1), tiles);
    (effects, ledger)
}

#[test]
fn losing_the_workshop_removes_only_its_flat_contribution() {
    let content = Content::load(CONTENT).unwrap();
    let (mut effects, mut ledger) = example(&content, &SOURCES);
    assert_eq!(ledger.total.production.hundredths(), 1950);
    assert_eq!(
        json!(ledger.lines),
        json!([
            {"source":"worked_tiles", "yield":"production", "amount":{"flat":10}},
            {"source":"golden_age", "yield":"production", "amount":{"percent":20}},
            {"source":"guild_charter", "yield":"production", "amount":{"percent":10}},
            {"source":"metal_casting", "yield":"production", "amount":{"flat":2}},
            {"source":"workshop", "yield":"production", "amount":{"flat":3}}
        ])
    );
    let tiles = [(
        Yields {
            production: 5,
            ..Yields::default()
        },
        Some(Improvement::named("mine")),
    ); 2];
    let other = effects.ledger(&content, at(CityId(2), 1), tiles);
    effects.lose("workshop", Some(CITY));
    let without = effects.ledger(&content, at(CITY, 1), tiles);
    assert_eq!(without.total.production.hundredths(), 1560);
    ledger.lines.retain(|line| line.source != "workshop");
    assert_eq!(without.lines, ledger.lines);
    assert_eq!(other, without);
}

#[test]
fn all_acquisition_orders_give_the_same_ledger() {
    fn permute(content: &Content, sources: &mut [&str], index: usize, expected: &Ledger) {
        if index == sources.len() {
            assert_eq!(&example(content, sources).1, expected, "{sources:?}");
        }
        for i in index..sources.len() {
            sources.swap(i, index);
            permute(content, sources, index + 1, expected);
            sources.swap(i, index);
        }
    }
    let content = Content::load(CONTENT).unwrap();
    let (_, ledger) = example(&content, &SOURCES);
    let mut sources = SOURCES;
    permute(&content, &mut sources, 0, &ledger);
}

fn with_extra_policy(effect: Value) -> Value {
    let mut data: Value = serde_json::from_str(CONTENT).unwrap();
    data["entries"]["quarry_rights"] = json!({"source":"policy", "effects":[effect]});
    data
}

#[test]
fn a_sixth_source_needs_only_data_and_all_its_conditions_must_hold() {
    let data = with_extra_policy(json!({
        "kind":{"yield":"production"}, "amount":{"flat":1},
        "conditions":[{"building":"workshop"}, "golden_age"]
    }));
    let content = Content::load(&data.to_string()).unwrap();
    let mut order = SOURCES.to_vec();
    order.push("quarry_rights");
    let (effects, ledger) = example(&content, &order);
    assert_eq!(ledger.total.production.hundredths(), 2080);
    let other = effects.ledger(&content, at(CityId(2), 1), []);
    assert_eq!(other.total.production.hundredths(), 0);
    let expired = effects.ledger(&content, at(CITY, 11), []);
    assert_eq!(expired.total.production.hundredths(), 330);
}

#[test]
fn invalid_content_names_the_entry_and_field_before_play() {
    for (field, value) in [
        ("kind", json!({"multiply":"production"})),
        ("conditions", json!(["at_dusk"])),
        ("conditions", json!([{"building":"missing"}])),
        ("conditions", json!([{"building":"guild_charter"}])),
    ] {
        let mut effect = json!({"kind":{"yield":"food"}, "amount":{"flat":1}});
        effect[field] = value;
        let error = Content::load(&with_extra_policy(effect).to_string()).unwrap_err();
        assert!(
            error.contains("quarry_rights") && error.contains(field),
            "{error}"
        );
    }
}

#[test]
fn a_connection_adds_its_yields_only_while_connected_and_counts_whole_groups_of_citizens() {
    let content = Content::load(CONTENT).unwrap();
    let gold = |population, connected| {
        let situation = Situation {
            population,
            connected,
            ..at(CITY, 1)
        };
        let ledger = Effects::default().ledger(&content, situation, []);
        ledger.total.gold.hundredths()
    };
    assert_eq!(
        [1, 2, 3, 5, 6].map(|size| gold(size, true)),
        [200, 200, 300, 300, 400]
    );
    assert_eq!(gold(6, false), 0);

    let mut data: Value = serde_json::from_str(CONTENT).unwrap();
    for (effect, field) in [
        (
            json!({"kind":{"grant":"worker"}, "amount":{"flat":1}}),
            "connection.effects[0]",
        ),
        (
            json!({"kind":{"yield":"gold"}, "amount":{"flat":1}, "per":{"citizens":0}}),
            "citizens",
        ),
    ] {
        data["entries"]["connection"]["effects"] = json!([effect]);
        let error = Content::load(&data.to_string()).unwrap_err();
        assert!(error.contains(field), "{error}");
    }
    let refused = Effects::default().acquire(&content, "connection", None, 1);
    assert!(refused.unwrap_err().contains("cannot be acquired"));
}

fn mining_city() -> World {
    let definition = serde_json::from_value(json!({
        "map": {"columns":4, "rows":3, "tiles":[
            {"at":{"column":1,"row":0}, "improvement":"mine", "yields":{"production":5}},
            {"at":{"column":2,"row":1}, "improvement":"mine", "yields":{"production":5}},
            {"at":{"column":0,"row":1}, "improvement":"mine", "yields":{"production":1}}
        ]},
        "city_center":{"food":4},
        "buildings":[{"id":"workshop","cost":4},{"id":"storehouse","cost":200}],
        "sources":["metal_casting", "golden_age", "guild_charter"],
        "settler":{"id":1,"at":{"column":1,"row":1}}
    }))
    .unwrap();
    let mut world = World::new(&definition, Content::load(CONTENT).unwrap()).unwrap();
    world
        .apply(&Order::FoundCity { settler: UnitId(1) })
        .unwrap();
    world
        .apply(&Order::SetProduction {
            city: CITY,
            queue: vec!["workshop".into(), "storehouse".into()],
        })
        .unwrap();
    world
}

#[test]
fn a_worker_grant_survives_previews_reload_and_reacquisition() {
    let mut world = mining_city();
    assert_eq!(world.preview_settlement().workers, 1);
    assert_eq!(world.preview_settlement().workers, 1);
    assert_eq!(world.effects().workers_granted(), 0);
    world.begin_turn(0, 2);
    assert_eq!(world.effects().workers_granted(), 1);
    let saved = serde_json::to_string(world.effects()).unwrap();
    let content = Content::load(CONTENT).unwrap();
    let mut restored = Effects::load(&content, &saved).unwrap();
    assert_eq!(restored.workers_granted(), 1);
    restored.lose("workshop", Some(CITY));
    let saved = serde_json::to_string(&restored).unwrap();
    let mut restored = Effects::load(&content, &saved).unwrap();
    restored
        .acquire(&content, "workshop", Some(CITY), 3)
        .unwrap();
    assert_eq!(restored.workers_granted(), 1);
}

#[test]
fn restored_sources_and_grants_must_agree_with_content() {
    let content = Content::load(CONTENT).unwrap();
    let (effects, _) = example(&content, &SOURCES);
    for (field, damaged) in [
        ("acquired", json!({"missing_policy": 1})),
        ("buildings", json!({"1": ["guild_charter"]})),
        ("grants_paid", json!([])),
        ("workers", json!(2)),
    ] {
        let mut save = json!(effects);
        save[field] = damaged;
        let error = Effects::load(&content, &save.to_string()).unwrap_err();
        assert!(error.contains(field), "{error}");
    }
}

#[test]
fn large_stacks_keep_exact_hundredths_in_the_ledger_and_json() {
    let boost = json!({"kind":{"yield":"production"}, "amount":{"percent":65535}, "per":{"worked_improvement":"mine"}});
    let mut data = with_extra_policy(boost.clone());
    let effects = data["entries"]["quarry_rights"]["effects"]
        .as_array_mut()
        .unwrap();
    effects.resize(25, boost);
    effects.push(json!({"kind":{"yield":"production"}, "amount":{"percent":1}}));
    let content = Content::load(&data.to_string()).unwrap();
    let mut held = Effects::default();
    held.acquire(&content, "quarry_rights", None, 1).unwrap();
    let base = Yields {
        production: u32::MAX,
        ..Yields::default()
    };
    let tiles = [(base, Some(Improvement::named("mine"))); 36]
        .into_iter()
        .chain([(base, None)]);
    let total = held.ledger(&content, at(CITY, 1), tiles).total.production;
    assert_eq!(total.hundredths(), 9_372_989_750_164_353_915);
    assert_eq!(
        serde_json::to_string(&total).unwrap(),
        "93729897501643539.15"
    );
}

#[test]
fn excessive_grants_are_rejected_before_acquisition() {
    let grant = r#"{"kind":{"grant":"worker"},"amount":{"flat":65535}}"#;
    let effects = vec![grant; 65_538].join(",");
    let text = format!(
        r#"{{"version":1,"entries":{{"levy":{{"source":"policy","effects":[{effects}]}}}}}}"#
    );
    let error = Content::load(&text).unwrap_err();
    assert!(
        error.contains("levy") && error.contains("effects"),
        "{error}"
    );
}

#[test]
fn only_worked_mines_count_and_the_last_golden_round_pays_in_full() {
    let mut world = mining_city();
    for round in 2..=11 {
        let preview = world.preview_settlement();
        assert_eq!(world.begin_turn(0, round), preview);
        let city = &preview.cities[0];
        let expected = match round {
            2 => 780,
            3..=7 => 1170,
            8..=10 => 1950,
            11 => 1650,
            _ => unreachable!(),
        };
        assert_eq!(
            city.production_added.hundredths(),
            expected,
            "round {round}"
        );
        assert_eq!(city.ledger.total.production, city.production_added);
        if round == 11 {
            assert_eq!(city.production_stored.hundredths(), 13730);
            assert!(
                !city
                    .ledger
                    .lines
                    .iter()
                    .any(|line| line.source == "golden_age")
            );
        }
    }
}

#[test]
fn the_storehouse_first_feeds_settlement_seven() {
    #[derive(Deserialize)]
    struct Scenario {
        world: WorldDefinition,
        steps: Vec<Step>,
    }
    #[derive(Deserialize)]
    struct Step {
        order: Order,
    }
    let scenario: Scenario =
        serde_json::from_str(include_str!("../../../scenarios/first-city.json")).unwrap();
    let mut world = World::new(&scenario.world, Content::load(CONTENT).unwrap()).unwrap();
    let mut rows = Vec::new();
    for step in scenario.steps {
        for event in world.apply(&step.order).unwrap() {
            if let Event::TurnEnded { round, .. } = event {
                let settlement = world.begin_turn(0, round + 1);
                let city = &settlement.cities[0];
                rows.push(json!([
                    city.food_surplus,
                    city.food_stored,
                    city.population,
                    city.production_added,
                    city.production_stored,
                    settlement.gold
                ]));
            }
        }
    }
    assert_eq!(
        rows[5..],
        [json!([2, 6, 2, 4, 2, 6]), json!([4, 10, 2, 4, 6, 7])]
    );
}
