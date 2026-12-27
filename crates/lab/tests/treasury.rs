#[allow(dead_code)]
mod common;

use std::path::{Path, PathBuf};

use common::frontier::frontier;
use common::{RULES, SHIPPED};
use rivals::{Goal, Memory, Turn};
use serde_json::{Value, json};
use session::{Instruction, News, Session, Standing};
use sim::{
    ActorId, Bill, CityId, CityView, Content, Event, Hex, Moves, Order, Refusal, Resource,
    Settlement, Unit, UnitId, UnitKind, World, WorldDefinition,
};

const HUMAN: ActorId = ActorId(1);
const CAPITAL: CityId = CityId(1);
const SECOND: CityId = CityId(2);
const RICHEST: Hex = Hex { column: 2, row: 3 };
const RICH: Hex = Hex { column: 3, row: 3 };
const FAIR: Hex = Hex { column: 4, row: 4 };
const POOR: Hex = Hex { column: 2, row: 4 };

fn hex(column: u16, row: u16) -> Hex {
    Hex { column, row }
}

fn rules_with(edit: impl FnOnce(&mut Value)) -> String {
    let mut rules: Value = serde_json::from_str(RULES).unwrap();
    let entries = &mut rules["entries"];
    entries["upkeep"] = json!({
        "source": {"upkeep": {"free_units": 4, "gold_per_unit": 1, "road_hexes_per_gold": 2}},
        "effects": []
    });
    for (building, upkeep) in [("workshop", 1), ("bellows", 2)] {
        entries[building]["source"]["building"]["upkeep"] = json!(upkeep);
    }
    let shipped: Value = serde_json::from_str(SHIPPED).unwrap();
    entries["venice"] = shipped["entries"]["venice"].clone();
    edit(entries);
    rules.to_string()
}

fn rules() -> String {
    rules_with(|_| {})
}

fn opened(world: &Value) -> Session {
    let world: WorldDefinition = serde_json::from_value(world.clone()).unwrap();
    Session::new(world, &rules()).unwrap()
}

fn saved_as(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("treasury-{name}.json"))
}

fn reloaded(game: &Session, name: &str) -> Session {
    let path = saved_as(name);
    game.save(&path).unwrap();
    let loaded = Session::load(&path, &rules()).unwrap();
    assert_eq!(loaded.world().observe(), game.world().observe());
    loaded
}

fn give(game: &mut Session, order: Value) -> Result<Vec<Event>, Refusal> {
    let order: Order = serde_json::from_value(order).unwrap();
    game.play(HUMAN, &order).map(|played| played.events)
}

fn end_turn(game: &mut Session) -> Settlement {
    let events = give(game, json!("end_turn")).unwrap();
    let mut settlements = events.into_iter().filter_map(|event| match event {
        Event::Settled(settlement) => Some(settlement),
        _ => None,
    });
    settlements.next().expect("an ended turn settles accounts")
}

fn work(game: &mut Session, tile: Hex) {
    let locked = game.world().inspect_city(CAPITAL).unwrap().locked_tiles;
    for old in locked {
        give(game, json!({"release_citizen": {"city": 1, "tile": old}})).unwrap();
    }
    give(game, json!({"lock_citizen": {"city": 1, "tile": tile}})).unwrap();
}

fn queue(game: &mut Session, items: &[&str]) {
    give(game, json!({"set_production": {"city": 1, "queue": items}})).unwrap();
}

fn invest(game: &mut Session, building: &str) -> Result<Vec<Event>, Refusal> {
    give(game, json!({"invest": {"city": 1, "building": building}}))
}

fn buy(game: &mut Session, product: &str) -> Result<Vec<Event>, Refusal> {
    give(game, json!({"buy_unit": {"city": 1, "product": product}}))
}

fn gold(game: &Session) -> i128 {
    game.world().observe().gold.hundredths()
}

fn capital(game: &Session) -> CityView {
    game.world().inspect_city(CAPITAL).unwrap()
}

fn units(game: &Session) -> Vec<Unit> {
    game.world().map().units.clone()
}

fn named(bills: &[Bill]) -> Vec<(CityId, &str)> {
    let bills = bills.iter();
    bills
        .map(|bill| (bill.city, bill.building.as_str()))
        .collect()
}

fn spending_empire() -> Value {
    let land = |at: Hex, gold: u32| json!({"at": at, "yields": {"gold": gold}});
    json!({
        "map": {"columns": 16, "rows": 9, "tiles": [
            land(RICHEST, 8), land(RICH, 6), land(FAIR, 3), land(POOR, 1),
            {"at": hex(2, 5), "road": "complete"}, {"at": hex(3, 5), "road": "complete"},
            {"at": hex(12, 4), "road": "damaged"}, {"at": hex(7, 7), "road": "complete"}
        ]},
        "city_center": {"food": 2, "gold": 1}, "buildings": [],
        "settler": {"id": 1, "at": hex(0, 0)},
        "cities": [
            {"owner": 1, "at": hex(3, 4), "buildings": ["workshop", "bellows"]},
            {"owner": 1, "at": hex(11, 4), "buildings": ["workshop"]}
        ],
        "units": [
            {"owner": 1, "id": 2, "kind": "scout", "at": hex(6, 0)},
            {"owner": 1, "id": 3, "kind": "warrior", "at": hex(8, 0)},
            {"owner": 1, "id": 4, "kind": "worker", "at": hex(10, 0)},
            {"owner": 1, "id": 5, "kind": "worker", "at": hex(12, 0)},
            {"owner": 1, "id": 6, "kind": "worker", "at": hex(14, 0)}
        ]
    })
}

#[test]
fn a_shortfall_closes_buildings_in_the_displayed_order_then_takes_one_unit() {
    let mut game = opened(&spending_empire());
    work(&mut game, RICHEST);
    assert_eq!(end_turn(&mut game).gold.hundredths(), 200);
    let order = [
        (CAPITAL, "bellows"),
        (SECOND, "workshop"),
        (CAPITAL, "workshop"),
    ];
    let book = game.world().rulebook();
    assert_eq!(named(&game.world().observe().bills(book)), order);
    assert_eq!(capital(&game).output.production.hundredths(), 345);

    let none: &[(CityId, &str)] = &[];
    let scouts_and_soldiers_first = Some(UnitId(3));
    for (tile, left, closed, reopened, gone, let_go) in [
        (FAIR, 100, &order[..1], none, None, 0),
        (FAIR, 0, none, none, None, 0),
        (POOR, 0, &order[1..], none, scouts_and_soldiers_first, 100),
        (RICH, 100, none, &order[..], None, 0),
    ] {
        work(&mut game, tile);
        let expected = game.world().preview_settlement();
        let mut again = reloaded(&game, "shortfall");
        let settled = end_turn(&mut game);
        assert_eq!(settled, expected);
        assert_eq!(settled, end_turn(&mut again));
        let payment = &settled.payment;
        assert_eq!(settled.gold.hundredths(), left);
        assert_eq!(named(&payment.closed), closed);
        assert_eq!(named(&payment.reopened), reopened);
        assert_eq!(payment.disbanded.map(|unit| unit.id), gone);
        assert_eq!(payment.let_go.hundredths(), let_go);
        reloaded(&game, "shortfall");
    }
    assert_eq!(units(&game).len(), 6);
    assert_eq!(game.replay(&rules()).unwrap(), game.world().observe());
    let news = game.notices().iter().filter(|notice| {
        matches!(
            notice.kind,
            News::Closed { .. } | News::Reopened { .. } | News::Disbanded { .. }
        )
    });
    assert_eq!(
        news.map(|notice| notice.round).collect::<Vec<_>>(),
        [3, 5, 5, 5, 6, 6, 6]
    );
}

#[test]
fn a_closed_building_stops_working_but_stands_and_keeps_what_it_granted() {
    let mut game = opened(&spending_empire());
    work(&mut game, POOR);
    let paid_for = end_turn(&mut game);
    assert_eq!(paid_for.cities[0].production_added.hundredths(), 0);
    assert_eq!(named(&paid_for.payment.closed).len(), 3);
    let city = capital(&game);
    assert_eq!(city.output.production.hundredths(), 0);
    assert_eq!(city.closed, city.buildings);
    assert!(city.sources.iter().all(|line| !line.upkeep));
    assert_eq!(
        give(
            &mut game,
            json!({"set_production": {"city": 1, "queue": ["workshop"]}})
        ),
        Err(Refusal::AlreadyBuilt("workshop".into()))
    );
    let workers = |game: &Session| {
        let units = units(game).into_iter();
        units.filter(|unit| unit.kind == UnitKind::Worker).count()
    };
    assert_eq!(workers(&game), 4);
    assert!(game.world().pending().is_empty());
}

fn nothing_coming_in() -> Value {
    let kinds = [
        "warrior", "worker", "scout", "worker", "settler", "worker", "warrior",
    ];
    let units = kinds.iter().enumerate().map(|(index, kind)| {
        let at = hex(2 * index as u16, 0);
        json!({"owner": 1, "id": 2 + index, "kind": kind, "at": at})
    });
    let mut units: Vec<_> = units.collect();
    units.push(json!({"owner": 1, "id": 9, "kind": "worker", "at": hex(3, 5)}));
    json!({
        "map": {"columns": 16, "rows": 9, "tiles": []},
        "city_center": {"food": 2}, "buildings": [], "sources": ["furrows"],
        "settler": {"id": 1, "at": hex(15, 8)},
        "cities": [{"owner": 1, "at": hex(3, 4)}],
        "units": units
    })
}

#[test]
fn an_empire_without_income_loses_a_unit_a_round_until_only_the_free_ones_remain() {
    let mut game = opened(&nothing_coming_in());
    let (walker, builder) = (UnitId(8), UnitId(9));
    let order = Some(Standing::GoTo(hex(12, 8)));
    let long_walk = Instruction {
        unit: walker,
        order,
    };
    game.instruct(long_walk).unwrap();
    let mut gone = Vec::new();
    while gone.len() < 5 {
        if gone.len() == 3 {
            give(
                &mut game,
                json!({"improve": {"worker": builder, "improvement": "farm"}}),
            )
            .unwrap();
        }
        let settled = end_turn(&mut game);
        assert_eq!(settled.gold.hundredths(), 0);
        let left = settled.payment.disbanded.unwrap();
        gone.push(left.id.0);
        assert_eq!(units(&game).len(), 9 - gone.len());
        assert!(game.standing().is_empty());
        assert!(game.world().observe().projects.is_empty());
        game = reloaded(&game, "no-income");
    }
    assert_eq!(gone, [8, 4, 2, 9, 7]);
    for _ in 0..3 {
        assert_eq!(end_turn(&mut game).payment.disbanded, None);
    }
    assert!(game.replay(&rules()).is_ok());
}

fn growing_city(gold: u32, production: u32) -> Value {
    json!({
        "map": {"columns": 9, "rows": 7, "tiles": []},
        "city_center": {"food": 2, "gold": gold, "production": production}, "buildings": [],
        "settler": {"id": 1, "at": hex(8, 6)},
        "cities": [{"owner": 1, "at": hex(3, 3)}]
    })
}

#[test]
fn an_investment_is_made_once_whatever_happens_to_the_queue_or_the_game() {
    let mut game = opened(&growing_city(40, 5));
    queue(&mut game, &["workshop"]);
    end_turn(&mut game);
    assert_eq!(capital(&game).progress["workshop"].hundredths(), 500);

    let once = Err(Refusal::InvestedBefore("workshop".into()));
    let events = invest(&mut game, "workshop").unwrap();
    let [Event::Invested { cost, saved, .. }] = &events[..] else {
        panic!("{events:?}")
    };
    assert_eq!([cost.hundredths(), saved.hundredths()], [3600, 1200]);
    assert_eq!(gold(&game), 400);
    assert_eq!(invest(&mut game, "workshop"), once);

    for changed in [
        &["storehouse", "workshop"][..],
        &["storehouse"],
        &["workshop"],
    ] {
        queue(&mut game, changed);
        game = reloaded(&game, "investment");
        end_turn(&mut game);
        if changed.contains(&"workshop") {
            assert_eq!(invest(&mut game, "workshop"), once, "{changed:?}");
        }
    }
    let reached = capital(&game).progress["workshop"].hundredths();
    assert_eq!(reached, 1000);
    let mut turns = 0;
    while !capital(&game).buildings.contains("workshop") {
        end_turn(&mut game);
        turns += 1;
    }
    assert_eq!(turns, 2);
    assert!(capital(&game).invested.is_empty());
    assert!(game.replay(&rules()).is_ok());
}

#[test]
fn an_investment_is_forecast_exactly_and_refused_where_it_makes_no_sense() {
    let mut game = opened(&growing_city(12, 4));
    queue(&mut game, &["workshop", "worker"]);
    let refused = |game: &mut Session, building: &str| {
        let before = game.world().observe();
        let refusal = invest(game, building).unwrap_err();
        assert_eq!(game.world().observe(), before);
        refusal
    };
    assert_eq!(refused(&mut game, "workshop"), Refusal::InsufficientGold);
    for other in ["worker", "storehouse", "palace"] {
        assert_eq!(
            refused(&mut game, other),
            Refusal::NoBuildingQueued(other.into())
        );
    }
    for _ in 0..4 {
        end_turn(&mut game);
    }
    let (seen, city) = (game.world().observe(), capital(&game));
    let book = game.world().rulebook();
    let turns = |city: &CityView| book.turns_to_finish(city, "workshop").unwrap();
    let purchases = seen.purchases(book, &city);
    let offered = purchases
        .iter()
        .find(|it| it.product.id == "workshop")
        .unwrap();
    assert_eq!(
        [offered.price, offered.saves].map(|it| it.hundredths()),
        [2100, 700]
    );
    assert_eq!(offered.refusal, None);
    let forecast = turns(&city.with_investment(offered));
    assert_eq!((turns(&city), forecast), (4, 2));
    invest(&mut game, "workshop").unwrap();
    end_turn(&mut game);
    end_turn(&mut game);
    assert!(capital(&game).buildings.contains("workshop"));

    queue(&mut game, &["storehouse"]);
    for _ in 0..2 {
        end_turn(&mut game);
    }
    let left = 1600 - capital(&game).progress["storehouse"].hundredths();
    assert!((1..200).contains(&left), "{left}");
    let nearly = Refusal::NearlyDone("storehouse".into());
    assert_eq!(refused(&mut game, "storehouse"), nearly);
}

#[test]
fn a_bought_civilian_arrives_at_once_without_movement() {
    let mut game = opened(&growing_city(60, 0));
    end_turn(&mut game);
    queue(&mut game, &["day_labor"]);
    let events = buy(&mut game, "worker").unwrap();
    let [Event::UnitBought { unit, cost, .. }] = events[..] else {
        panic!("{events:?}")
    };
    assert_eq!((cost.hundredths(), gold(&game)), (5400, 600));
    assert_eq!((unit.at, unit.movement), (hex(3, 3), Moves::ZERO));
    assert_eq!(capital(&game).queue, ["day_labor"]);
    let step = json!({"move": {"unit": unit.id, "path": [hex(4, 3)]}});
    assert!(give(&mut game, step.clone()).is_err());
    game = reloaded(&game, "worker");
    end_turn(&mut game);
    give(&mut game, step).unwrap();
    assert!(game.replay(&rules()).is_ok());
}

#[test]
fn a_purchase_follows_the_rules_of_training_and_a_refusal_costs_nothing() {
    let mut world = growing_city(120, 0);
    world["cities"][0]["population"] = json!(4);
    world["city_center"]["food"] = json!(8);
    world["rivals"] = json!([{"actor": 2}]);
    world["city_states"] = json!([{"actor": 9, "identity": "venice"}]);
    let cities = world["cities"].as_array_mut().unwrap();
    cities.push(json!({"owner": 9, "at": hex(7, 3), "population": 4}));
    let mut game = opened(&world);
    let turn_of_all = |game: &mut Session| {
        for seat in [1, 2, 9] {
            game.play(ActorId(seat), &Order::EndTurn).unwrap();
        }
    };
    turn_of_all(&mut game);
    let before = game.world().observe();
    for (product, refusal) in [
        ("swordsman", Refusal::NoResource(Resource::named("iron"))),
        ("storehouse", Refusal::NotForSale("storehouse".into())),
        ("day_labor", Refusal::NotForSale("day_labor".into())),
        ("palace", Refusal::NotForSale("palace".into())),
    ] {
        assert_eq!(buy(&mut game, product), Err(refusal), "{product}");
    }
    assert_eq!(game.world().observe(), before);

    buy(&mut game, "settler").unwrap();
    assert_eq!(capital(&game).population, 3);
    assert_eq!(gold(&game), 1200);
    assert_eq!(buy(&mut game, "worker"), Err(Refusal::InsufficientGold));
    assert_eq!(buy(&mut game, "settler"), Err(Refusal::TooSmall));

    game.play(HUMAN, &Order::EndTurn).unwrap();
    game.play(ActorId(2), &Order::EndTurn).unwrap();
    let settler = json!({"buy_unit": {"city": 1, "product": "settler"}});
    let settler: Order = serde_json::from_value(settler).unwrap();
    let refused = game.play(ActorId(9), &settler).unwrap_err();
    assert_eq!(refused, Refusal::OneCity);
}

#[test]
fn a_purchase_needs_a_free_hex() {
    let mut world = growing_city(60, 0);
    let island = hex(3, 3);
    let size = 9 * 7;
    let sea = (0..size).map(|index| hex(index % 9, index / 9));
    let land = [island, hex(8, 6)];
    let sea = sea.filter(|at| !land.contains(at));
    let sea: Vec<_> = sea
        .map(|at| json!({"at": at, "terrain": "coast"}))
        .collect();
    world["map"]["tiles"] = json!(sea);
    let mut game = opened(&world);
    for _ in 0..2 {
        end_turn(&mut game);
    }
    buy(&mut game, "worker").unwrap();
    let gold_left = gold(&game);
    assert_eq!(
        buy(&mut game, "worker"),
        Err(Refusal::NoRoom(UnitKind::Worker))
    );
    assert_eq!(gold(&game), gold_left);
}

#[test]
fn a_purchase_is_never_placed_on_land_that_is_only_remembered() {
    let city = hex(3, 4);
    let left_behind = hex(15, 8);
    let civilians = [hex(8, 0), hex(8, 4), hex(8, 8), hex(12, 0), hex(12, 4)];
    let land = |at: &Hex| *at == city || *at == left_behind || civilians.contains(at);
    let gold = |at: Hex| if at == RICHEST { 200 } else { 0 };
    let map = (0..16 * 9).map(|index| hex(index % 16, index / 16));
    let sea = map.filter(|at| !land(at));
    let sea = sea.map(|at| json!({"at": at, "terrain": "coast", "yields": {"gold": gold(at)}}));
    let mut units: Vec<_> = (2..)
        .zip(&civilians[1..])
        .map(|(id, at)| json!({"owner": 1, "id": id, "kind": "worker", "at": at}))
        .collect();
    units.push(json!({"owner": 1, "id": 6, "kind": "scout", "at": left_behind}));
    let mut game = opened(&json!({
        "map": {"columns": 16, "rows": 9, "tiles": sea.collect::<Vec<_>>()},
        "city_center": {"food": 2}, "buildings": [],
        "settler": {"id": 1, "at": civilians[0]},
        "cities": [{"owner": 1, "at": city}],
        "units": units
    }));
    work(&mut game, POOR);
    let gone = end_turn(&mut game).payment.disbanded.unwrap();
    assert_eq!((gone.kind, gone.at), (UnitKind::Scout, left_behind));
    work(&mut game, RICHEST);
    end_turn(&mut game);
    let map = game.world().map();
    assert!(map.tiles.contains_key(&left_behind) && !map.visible.contains(&left_behind));
    buy(&mut game, "worker").unwrap();
    assert_eq!(
        buy(&mut game, "worker"),
        Err(Refusal::NoRoom(UnitKind::Worker))
    );
}

#[test]
fn a_bought_soldier_takes_its_iron_at_once() {
    let mut world = growing_city(200, 0);
    world["sources"] = json!(["furrows", "stone_cutting"]);
    world["map"]["tiles"] = json!([
        {"at": hex(3, 2), "terrain": "hill", "resource": "iron", "improvement": "mine"}
    ]);
    let mut game = opened(&world);
    end_turn(&mut game);
    let events = buy(&mut game, "swordsman").unwrap();
    let [Event::UnitBought { unit, cost, .. }] = events[..] else {
        panic!("{events:?}")
    };
    assert_eq!(cost.hundredths(), 9000);
    assert_eq!(unit.supplied_by, Some(CAPITAL));
    let iron = Resource::named("iron");
    assert_eq!(capital(&game).resources[&iron].spare, 0);
    assert_eq!(buy(&mut game, "swordsman"), Err(Refusal::NoResource(iron)));
    game = reloaded(&game, "swordsman");
    assert_eq!(game.replay(&rules()).unwrap(), game.world().observe());
}

#[test]
fn an_investment_counts_what_the_last_item_left_over() {
    let mut game = opened(&growing_city(60, 13));
    queue(&mut game, &["storehouse"]);
    end_turn(&mut game);
    end_turn(&mut game);
    let offered = |game: &Session| {
        let (seen, city) = (game.world().observe(), capital(game));
        assert_eq!(city.production_overflow.hundredths(), 1000);
        let offers = seen.purchases(game.world().rulebook(), &city);
        let mut offers = offers.iter();
        let offer = offers.find(|it| it.product.id == "workshop").unwrap();
        [offer.price, offer.saves].map(|it| it.hundredths())
    };
    queue(&mut game, &["worker", "workshop"]);
    assert_eq!(offered(&game), [4500, 1500]);
    queue(&mut game, &["workshop"]);
    assert_eq!(offered(&game), [3000, 1000]);
    invest(&mut game, "workshop").unwrap();
    end_turn(&mut game);
    assert!(capital(&game).buildings.contains("workshop"));
}

fn upkeep_of(roads: &[(Hex, &str)], cities: Value) -> [i128; 2] {
    let tiles = roads.iter();
    let tiles = tiles.map(|(at, road)| json!({"at": at, "road": road}));
    let world = json!({
        "map": {"columns": 16, "rows": 9, "tiles": tiles.collect::<Vec<_>>()},
        "city_center": {"food": 2}, "buildings": [], "rivals": [{"actor": 2}],
        "settler": {"id": 1, "at": hex(0, 0)}, "cities": cities
    });
    let mut game = opened(&world);
    let mine = game.world().observe().upkeep.roads.hundredths();
    game.play(HUMAN, &Order::EndTurn).unwrap();
    [mine, game.world().observe().upkeep.roads.hundredths()]
}

#[test]
fn the_owner_of_the_land_pays_for_two_whole_road_hexes_at_a_time() {
    let cities = json!([
        {"owner": 1, "at": hex(3, 4)}, {"owner": 2, "at": hex(11, 4)}
    ]);
    let [mine, theirs] = [hex(3, 4), hex(11, 4)].map(|center| {
        [
            (center.column - 1, 4),
            (center.column + 1, 4),
            (center.column, 5),
        ]
        .map(|(c, r)| hex(c, r))
    });
    let whole = |at: &[Hex]| -> Vec<_> { at.iter().map(|&at| (at, "complete")).collect() };
    let outside = whole(&[hex(6, 0), hex(7, 0), hex(8, 0), hex(9, 0)]);
    let centers = whole(&[hex(3, 4), hex(11, 4)]);
    let damaged = [(mine[0], "damaged"), (mine[1], "complete")];
    for (roads, paid) in [
        (outside, [0, 0]),
        (centers, [0, 0]),
        (whole(&mine[..1]), [0, 0]),
        (damaged.to_vec(), [0, 0]),
        (whole(&mine), [100, 0]),
        (whole(&theirs[..2]), [0, 100]),
    ] {
        assert_eq!(upkeep_of(&roads, cities.clone()), paid, "{roads:?}");
    }
    let homeless = whole(&[hex(1, 0), hex(2, 0)]);
    assert_eq!(upkeep_of(&homeless, json!([])), [0, 0]);
}

#[test]
fn a_buildings_upkeep_is_taken_off_after_percentages() {
    let rules = rules_with(|entries| {
        entries["guild_charter"]["effects"] =
            json!([{"kind": {"yield": "gold"}, "amount": {"percent": 25}}]);
    });
    let mut world = growing_city(8, 0);
    world["cities"][0]["buildings"] = json!(["workshop"]);
    world["sources"] = json!(["guild_charter"]);
    let world: WorldDefinition = serde_json::from_value(world).unwrap();
    let world = World::new(&world, Content::load(&rules).unwrap()).unwrap();
    let city = world.inspect_city(CAPITAL).unwrap();
    assert_eq!(city.output.gold.hundredths(), 900);
    let lines = city.sources.iter().filter(|line| line.upkeep);
    assert_eq!(
        json!(lines.collect::<Vec<_>>()),
        json!([{"source": "workshop", "yield": "gold", "amount": {"flat": -1}, "upkeep": true}])
    );
}

#[test]
fn malformed_upkeep_names_its_field() {
    for (field, edit) in [
        (
            "entries.wages.source.upkeep",
            json!({"wages": {"source": {"upkeep":
                {"free_units": 0, "gold_per_unit": 0, "road_hexes_per_gold": 1}}, "effects": []}}),
        ),
        (
            "entries.upkeep.effects",
            json!({"upkeep": {"source": {"upkeep":
                {"free_units": 4, "gold_per_unit": 1, "road_hexes_per_gold": 2}},
                "effects": [{"kind": {"yield": "gold"}, "amount": {"flat": 1}}]}}),
        ),
        (
            "entries.weigh_house.source.building.upkeep",
            json!({"weigh_house": {"source": {"building":
                {"cost": 38, "upkeep": 1, "requires_unlock": true}},
                "effects": [{"kind": {"yield": "gold"}, "amount": {"flat": 4}}]}}),
        ),
        (
            "entries.upkeep.source.upkeep.road_hexes_per_gold",
            json!({"upkeep": {"source": {"upkeep":
                {"free_units": 4, "gold_per_unit": 1, "road_hexes_per_gold": 0}}, "effects": []}}),
        ),
    ] {
        let rules = rules_with(|entries| {
            for (id, entry) in edit.as_object().unwrap() {
                entries[id] = entry.clone();
            }
        });
        let error = Content::load(&rules).unwrap_err();
        assert!(error.contains(field), "{error:?} does not name {field}");
    }
}

#[test]
fn a_save_cannot_claim_an_impossible_closure_or_investment() {
    let mut game = opened(&spending_empire());
    work(&mut game, POOR);
    end_turn(&mut game);
    let path = saved_as("forged");
    game.save(&path).unwrap();
    let saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let empire = "/position/actors/0/empire";
    let everything = json!({"1": ["bellows", "workshop"], "2": ["workshop"]});
    for part in ["buildings", "closed"] {
        let part = format!("{empire}/effects/{part}");
        assert_eq!(saved["payload"].pointer(&part), Some(&everything));
    }
    let investment = |id: &str, saved: Value| json!({ id: saved });
    for (part, value) in [
        ("gold", json!(-50)),
        (
            "effects/buildings",
            json!({"1": ["bellows", "workshop"], "2": ["workshop"], "99": ["workshop"]}),
        ),
        ("effects/closed", json!({"1": ["storehouse"]})),
        ("effects/closed", json!({"3": ["workshop"]})),
        ("effects/closed", json!({"1": []})),
        ("cities/0/invested", investment("workshop", json!(1))),
        ("cities/0/invested", investment("storehouse", json!(9))),
        ("cities/0/invested", investment("storehouse", json!(0))),
        ("cities/0/invested", investment("worker", json!(2))),
        ("cities/0/invested", investment("palace", json!(2))),
    ] {
        let mut forged = saved.clone();
        let whole = format!("{empire}/{part}");
        let (parent, field) = whole.rsplit_once('/').unwrap();
        forged["payload"].pointer_mut(parent).unwrap()[field] = value.clone();
        forged["checksum"] = json!(sim::fingerprint(&forged["payload"]));
        std::fs::write(&path, forged.to_string()).unwrap();
        assert!(Session::load(&path, &rules()).is_err(), "{part}: {value}");
    }
}

const TURNS_IN_RESERVE: i128 = 5;

fn all_upkeep(game: &Session) -> i128 {
    let seen = game.world().observe();
    let bills = seen.bills(game.world().rulebook()).into_iter();
    let bills: i128 = bills.map(|bill| bill.gold.hundredths()).sum();
    seen.upkeep.total().hundredths() + bills
}

#[test]
fn a_planner_spends_only_above_its_reserve_and_rarely_runs_short() {
    let play = |seed| {
        let mut game = Session::new(frontier(seed), &rules()).unwrap();
        let mut memory = Memory::default();
        let mut bought = [0; 2];
        let mut closed = 0;
        while game.world().round() < 100 {
            let mut turn = Turn::new(&mut memory);
            loop {
                let world = game.world();
                let decision = turn.next(&world.observe(), world.rulebook());
                let reserve = TURNS_IN_RESERVE * all_upkeep(&game);
                let events = game.play(HUMAN, &decision.order).unwrap().events;
                let kind = match decision.goal {
                    Goal::Claim => Some(0),
                    Goal::Invest => Some(1),
                    _ => None,
                };
                if let Some(kind) = kind {
                    bought[kind] += 1;
                    assert!(gold(&game) >= reserve, "seed {seed}: {decision:?}");
                }
                if decision.order == Order::EndTurn {
                    let Some(Event::Settled(settled)) = events.get(1) else {
                        panic!("{events:?}")
                    };
                    closed += settled.payment.closed.len();
                    assert_eq!(settled.payment.disbanded, None, "seed {seed}");
                    break;
                }
            }
        }
        (bought, closed)
    };
    let played = std::thread::scope(|scope| {
        let runs: Vec<_> = (0..8).map(|seed| scope.spawn(move || play(seed))).collect();
        let runs = runs.into_iter().map(|run| run.join().unwrap());
        runs.collect::<Vec<_>>()
    });
    println!("land, investments and closures by seed: {played:?}");
    for kind in 0..2 {
        assert!(played.iter().any(|(bought, _)| bought[kind] > 0), "{kind}");
    }
    let closed: usize = played.iter().map(|(_, closed)| closed).sum();
    assert!(closed <= played.len(), "{closed} buildings closed");
}

#[test]
fn a_planner_with_gold_to_spare_buys_a_worker_for_every_three_hexes_to_improve() {
    let mut world = growing_city(60, 1);
    world["sources"] = json!(["furrows"]);
    let mut game = opened(&world);
    let mut memory = Memory::default();
    let mut hired = Vec::new();
    while hired.is_empty() && game.world().round() < 5 {
        let mut turn = Turn::new(&mut memory);
        loop {
            let world = game.world();
            let decision = turn.next(&world.observe(), world.rulebook());
            let reserve = TURNS_IN_RESERVE * all_upkeep(&game);
            game.play(HUMAN, &decision.order).unwrap();
            if let Order::BuyUnit { product, .. } = &decision.order {
                assert_eq!(decision.goal, Goal::Hire);
                assert!(gold(&game) >= reserve);
                hired.push(product.clone());
            }
            if decision.order == Order::EndTurn {
                break;
            }
        }
    }
    assert_eq!(hired, ["worker", "worker"]);
}

fn considers_a_road(hexes_per_gold: u32) -> bool {
    let rules = rules_with(|entries| {
        entries["upkeep"]["source"]["upkeep"]["road_hexes_per_gold"] = json!(hexes_per_gold);
    });
    let world = json!({
        "map": {"columns": 16, "rows": 9, "tiles": []},
        "city_center": {"food": 2}, "buildings": [], "sources": ["stone_cutting"],
        "settler": {"id": 1, "at": hex(15, 8)},
        "cities": [{"owner": 1, "at": hex(3, 4)}, {"owner": 1, "at": hex(9, 4)}],
        "units": [{"owner": 1, "id": 2, "kind": "worker", "at": hex(4, 4)}]
    });
    let world: WorldDefinition = serde_json::from_value(world).unwrap();
    let world = World::new(&world, Content::load(&rules).unwrap()).unwrap();
    let mut memory = Memory::default();
    let mut turn = Turn::new(&mut memory);
    let mut position = world.clone();
    loop {
        let decision = turn.next(&position.observe(), position.rulebook());
        if decision.goal == Goal::Improve {
            let mut options = decision.options.iter();
            return options.any(|choice| choice.option.starts_with("road"));
        }
        if decision.order == Order::EndTurn {
            return false;
        }
        position.apply(&decision.order).unwrap();
    }
}

#[test]
fn a_planner_lays_no_road_whose_upkeep_it_could_not_bear() {
    assert!(considers_a_road(5));
    assert!(!considers_a_road(1));
}
