#[allow(dead_code)]
mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::closed_pass::*;
use common::frontier::{self, HUMAN, frontier, play_human, whole_map};
use common::{RULES, printed, with_happiness};
use rivals::Memory;
use serde_json::{Value, json};
use session::{News, Session};
use sim::{
    ActorId, Content, Hex, KnownLink, KnownRight, LinkChange, Moves, Order, Refusal, RoadCondition,
    Terrain, Unit, UnitDefinition, UnitId, UnitKind, World, WorldDefinition,
};

const LAST_ROUND: u32 = 100;
const ROUNDS_TO_JOIN_A_CITY: u32 = 20;

fn hex(column: u16, row: u16) -> Hex {
    Hex { column, row }
}

fn pave(worker: UnitId) -> Value {
    json!({"improve": {"worker": worker, "improvement": "road"}})
}

fn go(unit: UnitId, path: &[Hex]) -> Value {
    json!({"move": {"unit": unit, "path": path}})
}

#[test]
fn the_closed_pass_matches_its_table() {
    let results: Vec<Value> =
        serde_json::from_value(printed(common::run_lab(&fixture_path()))).unwrap();
    let mut science = 0;
    let rows: Vec<_> = results
        .iter()
        .filter_map(|result| result["outcome"]["accepted"].as_array())
        .flatten()
        .filter_map(|event| event.get("settled"))
        .filter(|settlement| settlement["actor"] == 1)
        .map(|settlement| {
            let city = &settlement["cities"][1];
            science += settlement["research"]["science"].as_i64().unwrap();
            let totals = [
                city["production_stored"].as_i64().unwrap(),
                science,
                settlement["gold"].as_i64().unwrap(),
            ];
            assert_eq!(settlement["cities"][0]["connection"], connected(0, &[]));
            let iron = city["resources"]["iron"]["supply"].as_u64().unwrap();
            (city["connection"].clone(), iron, totals)
        })
        .collect();
    assert_eq!(
        rows,
        [
            (over_the_pass(), 2, [3, 2, 4]),
            (cut_off_by(PASS), 0, [6, 4, 4]),
            (over_the_bypass(), 2, [9, 6, 8]),
            (over_the_pass(), 2, [12, 8, 12]),
        ]
    );
    let last = &results.last().unwrap()["outcome"]["observed"];
    assert_eq!(last["research"]["progress"]["furrows"], 8);
    assert_eq!(last["cities"][1]["population"], 6);
}

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(0x5851f42d4c957f2d)
            .wrapping_add(0x14057b7ef767814f);
        (self.0 >> 33) as usize % sides
    }

    fn pick<T: Clone>(&mut self, choices: &[T]) -> Option<T> {
        choices.get(self.roll(choices.len().max(1))).cloned()
    }
}

fn a_land_of_random_roads(dice: &mut Dice) -> Value {
    let size = frontier::SIZE;
    let centers = [(3, 3), (10, 3), (3, 10), (20, 3), (13, 10), (20, 10)].map(|(c, r)| hex(c, r));
    let tiles: Vec<_> = whole_map()
        .map(|at| match dice.roll(20) {
            0..6 => json!({"at": at, "road": "complete"}),
            6 => json!({"at": at, "road": "damaged"}),
            _ => json!({"at": at}),
        })
        .collect();
    let cities = centers.iter().enumerate();
    let cities: Vec<_> = cities
        .map(|(index, at)| json!({"owner": 1 + index / 3, "at": at, "population": 3}))
        .collect();
    let kinds = ["worker", "worker", "worker", "scout", "scout", "settler"];
    let units = (0..24).map(|index| {
        let at = hex(1 + 2 * (index % 11), 6 + 2 * (index / 11));
        let kind = kinds[usize::from(index) % kinds.len()];
        json!({"owner": 1 + index % 2, "id": 10 + index, "kind": kind, "at": at})
    });
    json!({
        "map": {"columns": size.columns, "rows": size.rows, "tiles": tiles},
        "city_center": {"gold": 6, "culture": 3},
        "buildings": [],
        "sources": ["stone_cutting"],
        "rivals": [{"actor": 2, "sources": ["stone_cutting"]}],
        "settler": {"id": 1, "at": centers[0]},
        "cities": cities,
        "units": units.collect::<Vec<_>>()
    })
}

fn random_order(game: &Session, dice: &mut Dice) -> Option<Value> {
    let seen = game.world().observe();
    let units = seen.map.units.iter();
    let ready: Vec<Unit> = units
        .filter(|unit| unit.movement > Moves::ZERO)
        .copied()
        .collect();
    let unit = dice.pick(&ready);
    let other = 3 - seen.map.actor.0;
    let city = dice.pick(&seen.cities)?;
    match dice.roll(16) {
        0..6 => {
            let unit = unit?;
            let to: Vec<_> = seen.map.size.neighbors(unit.at).collect();
            Some(go(unit.id, &[dice.pick(&to)?]))
        }
        6..10 => Some(pave(unit?.id)),
        10 => Some(json!({"found_city": {"settler": unit?.id}})),
        11 => {
            let near: Vec<_> = seen.map.size.hexes_within(city.at, 3).collect();
            Some(json!({"buy_tile": {"city": city.city, "tile": dice.pick(&near)?}}))
        }
        12..14 => {
            let link = dice.pick(&seen.links)?.link.id;
            let right = json!({"link": link, "empire": other});
            Some(match dice.roll(3) {
                0 => json!({"withdraw_passage": right}),
                _ => json!({"grant_passage": right}),
            })
        }
        _ => Some(json!("end_turn")),
    }
}

#[test]
fn after_each_of_500_random_changes_the_links_match_a_full_derivation() {
    let mut dice = Dice(22);
    let definition = a_land_of_random_roads(&mut dice);
    let definition: WorldDefinition = serde_json::from_value(definition).unwrap();
    let mut game = Session::new(definition.clone(), RULES).unwrap();
    let mut last: BTreeMap<ActorId, Vec<KnownLink>> = BTreeMap::new();
    let mut changes = 0;
    let mut causes = BTreeMap::new();
    while changes < 500 {
        let Some(order) = random_order(&game, &mut dice) else {
            continue;
        };
        let actor = game.world().map().actor;
        if give(&mut game, &order).is_err() {
            continue;
        }
        let seen = game.world().observe();
        let links = seen.links.to_vec();
        let before = last.insert(seen.map.actor, links.clone());
        if before.is_none_or(|before| before == links) {
            continue;
        }
        changes += 1;
        let cause = match (&order, seen.map.actor == actor) {
            (Value::Object(order), true) => order.keys().next().unwrap().clone(),
            _ => "end_turn".into(),
        };
        *causes.entry(cause).or_insert(0) += 1;
        let saved = serde_json::to_string(&game.world().position()).unwrap();
        let content = Content::load(RULES).unwrap();
        let position = serde_json::from_str(&saved).unwrap();
        let derived = World::restore(&definition, content, position).unwrap();
        let derived = derived.observe();
        assert_eq!(derived.links, seen.links, "change {changes}: {order}");
        assert_eq!(derived.cities, seen.cities, "change {changes}: {order}");
    }
    for cause in ["move", "end_turn", "found_city", "buy_tile"] {
        assert!(
            causes.contains_key(cause),
            "nothing from {cause}: {causes:?}"
        );
    }
    assert!(game.replay(RULES).is_ok());
}

#[test]
fn a_foreign_road_laid_out_of_sight_changes_no_report_preview_or_refusal() {
    let spur = hex(6, 3);
    let mut world = hidden_road(hex(6, 7));
    world["rivals"][0]["sources"] = json!(["stone_cutting"]);
    for at in [HIDDEN, spur] {
        let tile = tile_of(&mut world, at).as_object_mut().unwrap();
        tile.remove("road");
    }
    let units = world["units"].as_array_mut().unwrap();
    for (id, at) in [(5, HIDDEN), (6, spur)] {
        units.push(json!({"owner": 2, "id": id, "kind": "worker", "at": at}));
    }
    let mut quiet = opened(&world);
    let mut busy = opened(&world);
    let unknown = "6,2>6,3";
    let paving = [pave(UnitId(5)), pave(UnitId(6))];
    for round in 1..=6 {
        assert_eq!(busy.world().observe(), quiet.world().observe());
        assert_eq!(connection(&busy), isolated(2, &[]));
        for game in [&mut busy, &mut quiet] {
            let nothing = Refusal::NoSuchLink(link(unknown));
            for change in [
                LinkChange::Passage(true),
                LinkChange::Condition(RoadCondition::Damaged),
            ] {
                assert_eq!(preview(game, unknown, change), Err(nothing.clone()));
            }
            let order = json!({"grant_passage": {"link": unknown, "empire": 2}});
            assert_eq!(give(game, &order), Err(nothing));
        }
        let joined = [&busy, &quiet].map(|game| {
            let world = game.world();
            let known = [hex(4, 3), hex(5, 3)];
            world.observe().preview_roads(world.rulebook(), &known)
        });
        assert_eq!(joined[0], joined[1]);
        let orders = if round == 1 { &paving[..] } else { &[] };
        assert_eq!(next_round(&mut busy, orders), next_round(&mut quiet, &[]));
    }
    end_turn(&mut busy);
    let theirs = busy.world().observe();
    assert!(theirs.map.tiles[&HIDDEN].tile.has_road());
    end_turn(&mut busy);
    give(&mut busy, &walk([6, 5, 4])).unwrap();
    assert!(json!(connection(&busy)).get("connected").is_some());
}

fn beyond_the_mountains(seed: u64) -> WorldDefinition {
    let mut definition = frontier(seed);
    for tile in &mut definition.map.tiles {
        if (10..14).contains(&tile.at.column) {
            tile.terrain = Terrain::Mountain;
            tile.yields = Default::default();
        }
    }
    definition.sources = vec!["stone_cutting".into()];
    let taken: BTreeSet<_> = definition.units.iter().map(|unit| unit.at).collect();
    let open = definition.map.tiles.iter().filter(|tile| {
        tile.at.column < 8 && tile.terrain.land_cost().is_some() && !taken.contains(&tile.at)
    });
    let workers = open.step_by(9).zip(100..).map(|(tile, id)| UnitDefinition {
        id: UnitId(id),
        owner: HUMAN,
        kind: UnitKind::Worker,
        at: tile.at,
    });
    let workers: Vec<_> = workers.collect();
    definition.units.extend(workers);
    definition
}

fn pave_everywhere(game: &mut Session) {
    let units = game.world().map().units.clone();
    let workers = units.iter().filter(|unit| unit.kind == UnitKind::Worker);
    for worker in workers {
        if give(game, &pave(worker.id)).is_err() && worker.movement > Moves::ZERO {
            let map = game.world().map();
            let mut steps = map.size.neighbors(worker.at);
            let next = steps.find(|at| {
                let seen = map.tiles.get(at).filter(|seen| !seen.tile.has_road());
                seen.is_some_and(|seen| seen.tile.terrain.land_cost().is_some())
            });
            if let Some(next) = next {
                let _ = give(game, &go(worker.id, &[next]));
            }
        }
    }
}

#[test]
fn foreign_roads_laid_out_of_sight_change_no_rival_decision() {
    for seed in 0..3 {
        let definition = beyond_the_mountains(seed);
        let mut games = [(); 2].map(|()| Session::new(definition.clone(), RULES).unwrap());
        for game in &mut games {
            game.start_trace();
        }
        for _ in 0..40 {
            pave_everywhere(&mut games[1]);
            for game in &mut games {
                game.play(HUMAN, &Order::EndTurn).unwrap();
            }
        }
        let roads = games.each_ref().map(|game| {
            let position = json!(game.world().position());
            position["roads"].as_array().map_or(0, Vec::len)
        });
        assert!(roads[1] > roads[0] + 20, "seed {seed}: {roads:?}");
        let [quiet, busy] = games.each_mut().map(Session::take_trace);
        assert!(quiet == busy, "seed {seed}: a rival decided differently");
    }
}

fn land_joins(definition: &WorldDefinition, owned: &BTreeSet<Hex>, from: Hex, to: Hex) -> bool {
    let tiles = definition.map.tiles.iter();
    let open = tiles.filter(|tile| tile.terrain.land_cost().is_some());
    let mut open: BTreeSet<_> = open.map(|tile| tile.at).collect();
    open.retain(|at| !owned.contains(at));
    let mut pending = vec![from];
    while let Some(at) = pending.pop() {
        if at == to {
            return true;
        }
        let next = frontier::SIZE
            .neighbors(at)
            .filter(|next| open.remove(next));
        pending.extend(next.collect::<Vec<_>>());
    }
    false
}

fn unjoined_cities(seed: u64) -> Vec<String> {
    let definition = frontier(seed);
    let mut game = Session::new(definition.clone(), &with_happiness(RULES)).unwrap();
    let mut memory = Memory::default();
    let mut cut_off_since = BTreeMap::<Hex, u32>::new();
    let seen = |game: &Session| {
        [0, 1].map(|seat| {
            let mut world = game.world().clone();
            world.begin_turn(seat, world.round());
            world.observe()
        })
    };
    while game.world().round() < LAST_ROUND {
        play_human(&mut game, &mut memory);
        for city in seen(&game).iter().flat_map(|seen| &seen.cities) {
            if city.connection.is_isolated() {
                let round = game.world().round();
                cut_off_since.entry(city.at).or_insert(round);
            } else {
                cut_off_since.remove(&city.at);
            }
        }
    }
    let [human, rival] = seen(&game);
    let mut cut_off = Vec::new();
    for (own, other) in [(&human, &rival), (&rival, &human)] {
        let foreign = other.cities.iter().flat_map(|city| &city.territory);
        let foreign: BTreeSet<_> = foreign.copied().collect();
        let capital = own.cities[0].at;
        for city in own.cities.iter().filter(|it| it.connection.is_isolated()) {
            let since = cut_off_since[&city.at];
            if since + ROUNDS_TO_JOIN_A_CITY <= LAST_ROUND
                && land_joins(&definition, &foreign, capital, city.at)
            {
                let actor = own.map.actor.0;
                let (name, at) = (&city.name, city.at);
                cut_off.push(format!(
                    "seed {seed}: {name} of empire {actor} at {at}, cut off since round {since}"
                ));
            }
        }
    }
    cut_off
}

#[test]
fn rivals_connect_every_city_that_land_allows_across_forty_seeds() {
    let cut_off: Vec<_> = std::thread::scope(|scope| {
        let runs = (0..40).map(|seed| scope.spawn(move || unjoined_cities(seed)));
        let runs: Vec<_> = runs.collect();
        runs.into_iter()
            .flat_map(|run| run.join().unwrap())
            .collect()
    });
    assert!(cut_off.is_empty(), "{}: {cut_off:#?}", cut_off.len());
}

const SCOUT: UnitId = UnitId(7);

fn long_road() -> Value {
    let on_road = |column: u16| {
        let mut tile = json!({"at": hex(column, 2), "road": "complete"});
        match column {
            5 => tile["terrain"] = json!("hill"),
            9 => tile["road"] = json!("damaged"),
            _ => {}
        }
        tile
    };
    json!({
        "map": {
            "columns": 14,
            "rows": 5,
            "tiles": (2..=12).map(on_road).collect::<Vec<_>>(),
            "rivers": [[hex(6, 2), hex(7, 2)]]
        },
        "city_center": {},
        "buildings": [],
        "sources": ["stone_cutting"],
        "settler": {"id": 1, "at": hex(1, 4)},
        "cities": [{"owner": 1, "at": hex(4, 2)}],
        "units": [{"owner": 1, "id": SCOUT, "kind": "scout", "at": hex(2, 2)}]
    })
}

#[test]
fn a_step_along_a_road_costs_half_a_move_unless_a_river_or_damage_is_in_the_way() {
    let mut game = opened(&long_road());
    let cost = |game: &Session, path: &[Hex]| {
        let preview = game.world().map().preview_move(SCOUT, path);
        preview.map(|preview| preview.cost.to_string())
    };
    let along = |to: u16| (3..=to).map(|column| hex(column, 2)).collect::<Vec<_>>();
    assert_eq!(cost(&game, &along(3)).unwrap(), "½");
    assert_eq!(cost(&game, &along(4)).unwrap(), "1");
    assert_eq!(cost(&game, &along(6)).unwrap(), "2");
    assert_eq!(cost(&game, &along(7)).unwrap(), "4");
    assert_eq!(cost(&game, &[hex(3, 2), hex(3, 3)]).unwrap(), "1½");
    let arrival = game
        .world()
        .map()
        .journeys(*game.world().map().unit(SCOUT).unwrap());
    assert_eq!(arrival.spent_on_arrival(hex(7, 2)), Some(Moves::whole(4)));

    let moved = give(&mut game, &go(SCOUT, &along(5))).unwrap();
    assert_eq!(json!(moved)[0]["moved"]["spent"], json!(1.5));
    assert_eq!(json!(moved)[0]["moved"]["remaining"], json!(2.5));
    let save = path("half-moves");
    game.save(&save).unwrap();
    let mut resumed = Session::load(&save, RULES).unwrap();
    assert_eq!(resumed.replay(RULES).unwrap(), game.world().observe());
    for game in [&mut game, &mut resumed] {
        give(game, &go(SCOUT, &[hex(6, 2)])).unwrap();
        give(game, &go(SCOUT, &[hex(7, 2)])).unwrap();
        assert_eq!(
            game.world().map().unit(SCOUT).unwrap().movement,
            Moves::ZERO
        );
        end_turn(game);
    }
    let onto_damage = [hex(8, 2), hex(9, 2)];
    assert_eq!(cost(&game, &onto_damage).unwrap(), "1½");
}

fn building_site() -> Value {
    json!({
        "map": {"columns": 14, "rows": 7, "tiles": [
            {"at": hex(2, 3), "terrain": "hill", "improvement": "mine", "resource": "iron"},
            {"at": hex(3, 3), "road": "damaged"},
            {"at": hex(4, 3)}
        ]},
        "city_center": {},
        "buildings": [],
        "sources": ["stone_cutting"],
        "rivals": [{"actor": 2}],
        "settler": {"id": 1, "at": hex(1, 6)},
        "cities": [
            {"owner": 1, "at": hex(3, 2)},
            {"owner": 2, "at": hex(9, 3)}
        ],
        "units": [
            {"owner": 1, "id": 10, "kind": "worker", "at": hex(2, 3)},
            {"owner": 1, "id": 11, "kind": "worker", "at": hex(3, 3)},
            {"owner": 1, "id": 12, "kind": "worker", "at": hex(4, 3)},
            {"owner": 1, "id": 13, "kind": "worker", "at": hex(6, 6)},
            {"owner": 1, "id": 14, "kind": "worker", "at": hex(3, 2)},
            {"owner": 1, "id": 15, "kind": "worker", "at": hex(8, 3)},
            {"owner": 1, "id": 16, "kind": "scout", "at": hex(4, 4)}
        ]
    })
}

#[test]
fn workers_lay_and_repair_roads_on_their_own_and_unowned_land_beside_improvements() {
    let mut world = building_site();
    let mut game = opened(&world);
    let before = game.world().observe();
    for id in [10, 11, 12, 13] {
        let started = give(&mut game, &pave(UnitId(id))).unwrap();
        assert_eq!(json!(started)[0]["improvement_started"]["remaining"], 2);
    }
    let refused = [
        (14, Refusal::AlreadyImproved(hex(3, 2))),
        (15, Refusal::ForeignLand(hex(8, 3))),
        (16, Refusal::NotWorker(UnitId(16))),
        (13, Refusal::InsufficientMovement(hex(6, 6))),
    ];
    for (id, refusal) in refused {
        assert_eq!(give(&mut game, &pave(UnitId(id))), Err(refusal));
    }
    assert_eq!(next_round(&mut game, &[]).improved, []);
    let done = next_round(&mut game, &[]).improved;
    let finished: Vec<_> = done.iter().map(|done| done.at).collect();
    assert_eq!(finished, [hex(2, 3), hex(3, 3), hex(4, 3), hex(6, 6)]);
    let after = game.world().observe();
    for at in finished {
        let [before, after] = [&before, &after].map(|seen| seen.map.tiles[&at].tile);
        assert!(after.has_road());
        assert_eq!(after.improvement, before.improvement);
        assert_eq!(
            (after.yields, after.resource),
            (before.yields, before.resource)
        );
    }
    assert_eq!(
        give(&mut game, &pave(UnitId(10))),
        Err(Refusal::AlreadyImproved(hex(2, 3)))
    );

    world["sources"] = json!([]);
    let locked = give(&mut opened(&world), &pave(UnitId(12)));
    assert!(matches!(locked, Err(Refusal::Locked { .. })), "{locked:?}");
}

fn meetings(game: &Session) -> Vec<(u32, Hex)> {
    let notices = game.notices().iter();
    let met = notices.filter(|notice| matches!(notice.kind, News::Met { .. }));
    met.map(|notice| (notice.round, notice.at)).collect()
}

#[test]
fn a_right_from_an_empire_never_seen_is_a_first_meeting_in_the_log_and_after_loading() {
    let mut world = with_the_pass_out_of_sight();
    let near = |id, column| {
        let at = hex(column, 2);
        json!({"owner": 1, "id": id, "kind": "warrior", "at": at})
    };
    world["units"] = json!([near(8, 8)]);
    let mut game = opened(&world);
    let grant = json!({"grant_passage": {"link": "6,2>5,2", "empire": 1}});
    assert_eq!(meetings(&game), []);
    next_round(&mut game, &[grant]);
    assert_eq!(meetings(&game), [(2, HIDDEN)]);

    let save = path("met-by-right");
    game.save(&save).unwrap();
    let mut resumed = Session::load(&save, RULES).unwrap();
    for game in [&mut game, &mut resumed] {
        give(game, &go(UnitId(8), &[hex(7, 2)])).unwrap();
        next_round(game, &[]);
        assert_eq!(meetings(game), [(2, HIDDEN)]);
    }
    assert_eq!(game.notices(), resumed.notices());
}

fn a_border_that_grew_out_of_sight() -> Value {
    let direct = (4..=14).map(|column| hex(column, 3));
    let detour = (3..=15).map(|column| hex(column, 5));
    let roads = direct.chain(detour).chain([hex(3, 4), hex(16, 4)]);
    let roads = roads.filter(|&at| at != hex(5, 3));
    let mut tiles: Vec<_> = roads
        .map(|at| json!({"at": at, "road": "complete"}))
        .collect();
    tiles.push(json!({"at": hex(5, 3), "road": "complete"}));
    json!({
        "map": {"columns": 20, "rows": 10, "tiles": tiles},
        "city_center": {"gold": 40},
        "buildings": [],
        "sources": ["stone_cutting"],
        "rivals": [{"actor": 2}],
        "settler": {"id": 1, "at": hex(3, 3)},
        "cities": [
            {"owner": 1, "at": hex(3, 3), "land": [hex(6, 3)]},
            {"owner": 1, "at": hex(15, 3), "population": 6, "land": [hex(12, 3)]},
            {"owner": 2, "at": hex(10, 0)}
        ],
        "units": [{"owner": 1, "id": 2, "kind": "scout", "at": hex(8, 5)}]
    })
}

#[test]
fn a_meeting_found_by_buying_a_hex_is_logged_at_once_and_after_loading() {
    let claimed = hex(10, 3);
    let buy = |tile: Hex| json!({"buy_tile": {"city": 1, "tile": tile}});
    let mut game = opened(&a_border_that_grew_out_of_sight());
    let away = [(9, 5), (10, 5), (11, 5), (11, 6), (11, 7)].map(|(c, r)| hex(c, r));
    give(&mut game, &go(UnitId(2), &away)).unwrap();
    next_round(&mut game, &[buy(hex(10, 2)), buy(claimed)]);
    let owner = |game: &Session| game.world().observe().map.tiles[&claimed].foreign_owner;
    assert_eq!((owner(&game), meetings(&game)), (None, vec![]));

    give(&mut game, &buy(hex(5, 3))).unwrap();
    assert_eq!(owner(&game), Some(ActorId(2)));
    assert_eq!(meetings(&game), [(2, claimed)]);
    let save = path("met-by-purchase");
    game.save(&save).unwrap();
    let mut resumed = Session::load(&save, RULES).unwrap();
    for game in [&mut game, &mut resumed] {
        next_round(game, &[]);
        assert_eq!(meetings(game), [(2, claimed)]);
        assert_eq!(game.replay(RULES).unwrap(), game.world().observe());
    }
}

#[test]
fn a_border_that_grows_over_a_used_road_out_of_sight_cuts_it_at_once() {
    let mut world = with_the_pass_out_of_sight();
    world["cities"][2].as_object_mut().unwrap().remove("land");
    world["city_center"] = json!({"gold": 20});
    world["units"] = json!([{"owner": 1, "id": 2, "kind": "scout", "at": LOOKOUT}]);
    let mut game = opened(&world);
    give(&mut game, &walk([5, 6, 7])).unwrap();
    let route = connected(10, &HIDDEN_ROUTE);
    assert_eq!(connection(&game), route);
    let owner = |game: &Session| game.world().observe().map.tiles[&HIDDEN].foreign_owner;
    assert_eq!(owner(&game), None);

    let bought = json!({"buy_tile": {"city": 1, "tile": HIDDEN}});
    next_round(&mut game, &[]);
    assert_eq!(connection(&game), route);
    let cut = next_round(&mut game, &[bought]);
    let link = "6,2>5,2";
    assert_eq!(json!(cut.cities[1].connection), cut_off_by(link));
    let seen = game.world().observe();
    assert_eq!(owner(&game), Some(ActorId(2)));
    let known = seen
        .links
        .iter()
        .find(|known| known.link.id.to_string() == link);
    assert_eq!(known.unwrap().link.controller, Some(ActorId(2)));
    assert_eq!(meetings(&game), [(3, HIDDEN)]);
    assert_eq!(game.replay(RULES).unwrap(), seen);
    let passage = json!({"grant_passage": {"link": link, "empire": 1}});
    next_round(&mut game, &[]);
    end_turn(&mut game);
    assert_eq!(give(&mut game, &passage), Err(Refusal::NotMet(HUMAN)));
}

fn rights(game: &Session) -> Vec<String> {
    let rights = game.world().observe().passage_rights;
    let shown = rights.iter().map(|KnownRight { right, partly }| {
        let until = right
            .until
            .map_or(String::new(), |end| format!(" until {end}"));
        let partly = if *partly { " partly" } else { "" };
        format!("{}{until}{partly}", right.link)
    });
    shown.collect()
}

fn granted_dead_end() -> Value {
    let road = (6..=8).map(|column| json!({"at": hex(column, 4), "road": "complete"}));
    json!({
        "map": {"columns": 16, "rows": 9, "tiles": road.collect::<Vec<_>>()},
        "city_center": {"gold": 1},
        "buildings": [],
        "sources": ["stone_cutting"],
        "rivals": [{"actor": 2, "sources": ["stone_cutting"]}],
        "settler": {"id": 1, "at": hex(1, 1)},
        "cities": [
            {"owner": 2, "at": hex(6, 4), "land": [hex(8, 4), hex(9, 4)]},
            {"owner": 1, "at": hex(12, 4)}
        ],
        "units": [
            {"owner": 1, "id": 2, "kind": "worker", "at": hex(8, 3)},
            {"owner": 1, "id": 3, "kind": "worker", "at": hex(8, 5)},
            {"owner": 2, "id": 9, "kind": "worker", "at": hex(9, 4)}
        ],
        "passage_rights": [{"link": "6,4>7,4", "empire": 1}]
    })
}

fn once_paved(workers: &[u32], theirs: &[u32]) -> Session {
    let mut game = opened(&granted_dead_end());
    let paving = |ids: &[u32]| ids.iter().map(|&id| pave(UnitId(id))).collect::<Vec<_>>();
    for order in paving(workers) {
        give(&mut game, &order).unwrap();
    }
    next_round(&mut game, &paving(theirs));
    next_round(&mut game, &[]);
    next_round(&mut game, &[]);
    game
}

#[test]
fn an_order_about_one_link_leaves_the_right_over_those_that_joined_it() {
    let [stem, north, south] = ["6,4>7,4", "8,4>8,3", "8,4>8,5"];
    let about = |link: &str| json!({"link": link, "empire": 1});
    let mut renewed = about(stem);
    renewed["until"] = json!(50);
    let ended = format!("{stem} until 50");
    for (order, left) in [
        (
            json!({"grant_passage": renewed}),
            vec![ended.as_str(), north, south],
        ),
        (json!({"withdraw_passage": about(stem)}), vec![north, south]),
        (json!({"withdraw_passage": about(north)}), vec![stem, south]),
    ] {
        let mut game = once_paved(&[2, 3], &[]);
        assert_eq!(rights(&game), [stem, north, south]);
        end_turn(&mut game);
        assert_eq!(rights(&game), [stem, north, south]);
        give(&mut game, &order).unwrap();
        assert_eq!(rights(&game), left, "{order}");
        end_turn(&mut game);
        assert_eq!(rights(&game), left, "{order}");
        assert_eq!(game.replay(RULES).unwrap(), game.world().observe());
    }
}

#[test]
fn a_right_over_part_of_a_link_is_shown_and_can_be_withdrawn_for_good() {
    let extended = "6,4>7,4";
    let withdrawn = json!({"withdraw_passage": {"link": extended, "empire": 1}});
    for withdraws in [false, true] {
        let mut game = once_paved(&[], &[9]);
        assert_eq!(rights(&game), [format!("{extended} partly")]);
        let links = game.world().observe().links;
        let known = links.iter().find(|known| known.link.id == link(extended));
        assert!(!known.unwrap().permitted);
        end_turn(&mut game);
        assert_eq!(rights(&game), [format!("{extended} partly")]);
        if withdraws {
            give(&mut game, &withdrawn).unwrap();
            assert_eq!(rights(&game), [""; 0]);
            assert!(matches!(
                give(&mut game, &withdrawn),
                Err(Refusal::NoPassage { .. })
            ));
        }
        end_turn(&mut game);
        give(&mut game, &pave(UnitId(2))).unwrap();
        next_round(&mut game, &[]);
        next_round(&mut game, &[]);
        let after: &[&str] = if withdraws {
            &[]
        } else {
            &[extended, "8,4>8,3"]
        };
        let whole = rights(&game).into_iter();
        let whole: Vec<_> = whole.filter(|right| !right.ends_with("partly")).collect();
        assert_eq!(whole, after);
    }
}

#[test]
fn both_sides_know_the_road_beyond_a_border_that_a_setup_opens() {
    let road = (5..=9).map(|column| json!({"at": hex(column, 4), "road": "complete"}));
    let mut game = opened(&json!({
        "map": {"columns": 18, "rows": 9, "tiles": road.collect::<Vec<_>>()},
        "city_center": {},
        "buildings": [],
        "rivals": [{"actor": 2}],
        "settler": {"id": 1, "at": hex(2, 4)},
        "cities": [
            {"owner": 2, "at": hex(10, 4), "land": [hex(8, 4), hex(7, 4)]},
            {"owner": 1, "at": hex(2, 4)}
        ],
        "units": [{"owner": 2, "id": 9, "kind": "scout", "at": hex(12, 4)}],
        "passage_rights": [{"link": "7,4>6,4", "empire": 1}]
    }));
    let held = rights(&game);
    assert_eq!(held.len(), 1);
    end_turn(&mut game);
    assert_eq!(rights(&game), held);
    let withdrawn = json!({"withdraw_passage": {"link": held[0], "empire": 1}});
    give(&mut game, &withdrawn).unwrap();
}

#[test]
fn a_worker_that_finished_a_job_is_not_bound_to_the_hex_it_stands_on() {
    let mut started = 0;
    for seed in [7, 13] {
        let mut game = Session::new(frontier(seed), RULES).unwrap();
        game.start_trace();
        while game.world().round() < 50 {
            game.play(HUMAN, &Order::EndTurn).unwrap();
        }
        let mut at_work = BTreeSet::new();
        for decision in game.take_trace().iter().flat_map(|turn| &turn.decisions) {
            let (unit, starts) = match &decision.order {
                Order::Improve { worker, .. } => (*worker, true),
                Order::Move { unit, .. } => (*unit, false),
                _ => continue,
            };
            if at_work.remove(&unit) {
                assert!(!decision.continued, "seed {seed}: {decision:?}");
            }
            if starts {
                at_work.insert(unit);
                started += 1;
            }
        }
    }
    assert!(started > 20, "only {started} jobs");
}

fn a_foreign_junction(rights: Value) -> Value {
    let along = (3..=11).map(|column| hex(column, 4));
    let road = along
        .chain([hex(7, 3)])
        .map(|at| json!({"at": at, "road": "complete"}));
    json!({
        "map": {"columns": 16, "rows": 9, "tiles": road.collect::<Vec<_>>()},
        "city_center": {"food": 2, "gold": 1},
        "buildings": [],
        "sources": ["stone_cutting"],
        "rivals": [{"actor": 2, "computer": true, "sources": ["stone_cutting"]}],
        "settler": {"id": 1, "at": hex(7, 2)},
        "cities": [
            {"owner": 1, "at": hex(7, 2), "land": [hex(7, 4)]},
            {"owner": 2, "at": hex(2, 4)},
            {"owner": 2, "at": hex(12, 4), "population": 6}
        ],
        "units": [
            {"owner": 2, "id": 2, "kind": "worker", "at": hex(3, 4)},
            {"owner": 2, "id": 3, "kind": "scout", "at": hex(6, 5)}
        ],
        "passage_rights": rights
    })
}

fn rival_is_joined(game: &Session) -> bool {
    let mut world = game.world().clone();
    world.begin_turn(1, world.round());
    !world.observe().cities[1].connection.is_isolated()
}

#[test]
fn a_right_over_one_arm_of_a_junction_does_not_stop_a_rival_building_a_bypass() {
    for rights in [json!([]), json!([{"link": "7,4>6,4", "empire": 2}])] {
        let mut game = opened(&a_foreign_junction(rights.clone()));
        assert!(!rival_is_joined(&game));
        let rounds = (1..=12).take_while(|_| {
            end_turn(&mut game);
            !rival_is_joined(&game)
        });
        assert!(rounds.count() < 12, "with {rights}");
    }
}

#[test]
fn a_rival_weighs_even_the_slowest_road() {
    let mut rules: Value = serde_json::from_str(RULES).unwrap();
    rules["entries"]["road"]["source"]["road"]["rounds"] = json!(u16::MAX);
    let world = serde_json::from_value(a_foreign_junction(json!([]))).unwrap();
    let mut game = Session::new(world, &rules.to_string()).unwrap();
    for _ in 0..3 {
        end_turn(&mut game);
    }
}
