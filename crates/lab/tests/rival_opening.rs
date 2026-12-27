#[allow(dead_code)]
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use common::frontier::{HUMAN, RIVAL, SIZE, frontier, play_human, whole_map, world};
use common::{RULES, printed};
use rivals::{Choice, Decision, Goal, Memory, Turn};
use serde_json::{Value, json};
use session::Session;
use sim::{
    CityDefinition, Event, Hex, Order, Terrain, TileDefinition, UnitDefinition, UnitId, UnitKind,
    World, WorldDefinition, Yields,
};

const LAST_ROUND: u32 = 100;
const LONGEST_WAIT: u32 = 10;
const LONGEST_SEARCH: u32 = 40;

fn walled(seed: u64) -> WorldDefinition {
    let mut definition = frontier(seed);
    for tile in &mut definition.map.tiles {
        if (10..14).contains(&tile.at.column) {
            tile.terrain = Terrain::Mountain;
            tile.yields = Yields::default();
        }
    }
    definition
}

fn uniform(terrain: Terrain, yields: Yields) -> BTreeMap<Hex, TileDefinition> {
    let tile = |at| TileDefinition {
        terrain,
        yields,
        ..TileDefinition::plain(at)
    };
    whole_map().map(|at| (at, tile(at))).collect()
}

fn position(game: &Session) -> Value {
    serde_json::to_value(game.world().position()).unwrap()
}

fn hex(value: &Value) -> Hex {
    serde_json::from_value(value.clone()).unwrap()
}

fn centers(position: &Value, seat: usize) -> Vec<Hex> {
    let cities = position["actors"][seat]["empire"]["cities"].as_array();
    cities
        .unwrap()
        .iter()
        .map(|city| hex(&city["at"]))
        .collect()
}

fn open_sites(definition: &WorldDefinition, position: &Value, from: Hex) -> BTreeSet<Hex> {
    let land: BTreeSet<_> = definition
        .map
        .tiles
        .iter()
        .filter(|tile| tile.terrain.land_cost().is_some())
        .map(|tile| tile.at)
        .collect();
    let mut reached = BTreeSet::from([from]);
    let mut pending = vec![from];
    while let Some(at) = pending.pop() {
        for to in SIZE.neighbors(at).filter(|to| land.contains(to)) {
            if reached.insert(to) {
                pending.push(to);
            }
        }
    }
    let cities: Vec<_> = (0..2).flat_map(|seat| centers(position, seat)).collect();
    reached.retain(|at| cities.iter().all(|city| city.distance(*at) >= 4));
    reached
}

struct Search {
    began: u32,
    at: Hex,
    arrived: u32,
}

struct Campaign {
    game: Session,
    definition: WorldDefinition,
    settlers: BTreeMap<(usize, u64), Search>,
}

impl Campaign {
    fn new(definition: WorldDefinition) -> Self {
        let mut game = Session::new(definition.clone(), RULES).unwrap();
        game.start_trace();
        Self {
            game,
            definition,
            settlers: BTreeMap::new(),
        }
    }

    fn check_round(&mut self) -> Result<Value, String> {
        for turn in self.game.take_trace() {
            if let Some(problem) = turn.cut_short {
                let order = &turn.decisions[turn.decisions.len() - 2].order;
                return Err(format!("round {}: {order:?}: {problem}", turn.round));
            }
            for decision in turn.decisions.iter().filter(|d| d.goal == Goal::Explore) {
                let unknown = |choice: &Choice| choice.factors["unknown_tiles"] > 0;
                if !unknown(&decision.options[0]) && decision.options.iter().any(unknown) {
                    return Err(format!(
                        "round {}: ignored unknown land: {decision:?}",
                        turn.round
                    ));
                }
            }
        }
        let position = position(&self.game);
        let round = self.game.world().round();
        for (seat, actor) in position["actors"].as_array().unwrap().iter().enumerate() {
            let empire = &actor["empire"];
            let cities = empire["cities"].as_array().unwrap();
            for city in cities {
                if seat == 1 && city["queue"].as_array().unwrap().is_empty() {
                    return Err(format!("round {round}: empty queue in {}", city["id"]));
                }
            }
            let known = empire["effects"]["acquired"].as_object().unwrap().len();
            let goals = empire["research"]["queue"].as_array().unwrap().len();
            if seat == 1 && !cities.is_empty() && known < 8 && goals == 0 {
                return Err(format!("round {round}: research stopped at {known}"));
            }
            for unit in actor["exploration"]["view"]["units"].as_array().unwrap() {
                if unit["kind"] == "settler" {
                    let id = (seat, unit["id"].as_u64().unwrap());
                    let at = hex(&unit["at"]);
                    let search = self.settlers.entry(id).or_insert(Search {
                        began: round,
                        at,
                        arrived: round,
                    });
                    if search.at != at {
                        search.at = at;
                        search.arrived = round;
                    }
                    let stuck = round - search.arrived >= LONGEST_WAIT
                        || round - search.began >= LONGEST_SEARCH;
                    let sites = if stuck {
                        open_sites(&self.definition, &position, at)
                    } else {
                        BTreeSet::new()
                    };
                    if !sites.is_empty() {
                        return Err(format!("round {round}: settler {id:?} is stuck at {at}"));
                    }
                }
            }
        }
        Ok(position)
    }

    fn run(&mut self, last_round: u32) -> Result<Value, String> {
        let mut memory = Memory::default();
        let mut latest = Value::Null;
        while self.game.world().round() < last_round {
            play_human(&mut self.game, &mut memory);
            latest = self.check_round()?;
        }
        Ok(latest)
    }

    fn fail(&self, name: &str, problem: &str) -> ! {
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("rival-{name}.json"));
        self.game.save(&path).unwrap();
        panic!("{name}: {problem}; replay {}", path.display())
    }
}

#[test]
fn twenty_seeds_play_a_hundred_rounds_without_refusals_stalls_or_empty_queues() {
    let reached_three = std::thread::scope(|scope| {
        let runs: Vec<_> = (0..20)
            .map(|seed| {
                scope.spawn(move || {
                    let mut campaign = Campaign::new(frontier(seed));
                    let name = format!("seed-{seed}");
                    let end = campaign
                        .run(LAST_ROUND)
                        .unwrap_or_else(|problem| campaign.fail(&name, &problem));
                    println!(
                        "opening {seed:02} {:016x}",
                        sim::fingerprint(&campaign.game.world().position())
                    );
                    let founded = centers(&end, 1);
                    let empire = &end["actors"][1]["empire"];
                    let sites = open_sites(&campaign.definition, &end, founded[0]);
                    if founded.len() < 3 && !sites.is_empty() {
                        campaign.fail(&name, &format!("{founded:?} but {sites:?} stay open"));
                    }
                    let improved = end["improvements"].as_array().unwrap().iter();
                    let improved = improved
                        .filter(|tile| {
                            founded
                                .iter()
                                .any(|city| city.distance(hex(&tile["at"])) <= 3)
                        })
                        .count();
                    let capital = empire["effects"]["buildings"]["1"].as_array();
                    let built = capital.map_or(0, Vec::len);
                    if improved < 3 || built < 5 {
                        campaign.fail(&name, &format!("{improved} improved, {built} built"));
                    }
                    founded.len() >= 3
                })
            })
            .collect();
        runs.into_iter()
            .map(|run| run.join().unwrap())
            .filter(|&reached| reached)
            .count()
    });
    assert!(reached_three >= 18, "only {reached_three} reached three");
}

#[test]
fn a_rival_on_one_small_island_stops_training_settlers_and_keeps_working() {
    let mut tiles = uniform(
        Terrain::Coast,
        Yields {
            food: 1,
            ..Yields::default()
        },
    );
    for (column, radius) in [(4, 2), (19, 1)] {
        for at in SIZE.hexes_within(Hex { column, row: 7 }, radius) {
            let tile = tiles.get_mut(&at).unwrap();
            tile.terrain = Terrain::Plain;
            tile.yields.food = 3;
        }
    }
    let mut definition = world(tiles, Vec::new());
    definition.city_center.production = 8;
    let mut campaign = Campaign::new(definition);
    let end = campaign
        .run(LAST_ROUND)
        .unwrap_or_else(|problem| campaign.fail("island", &problem));
    let rival = &end["actors"][1];
    assert_eq!(rival["empire"]["cities"].as_array().unwrap().len(), 1);
    assert_eq!(rival["empire"]["cities"][0]["queue"], json!(["day_labor"]));
    assert!(rival["empire"]["cities"][0]["population"].as_u64().unwrap() >= 4);
    let units = rival["exploration"]["view"]["units"].as_array().unwrap();
    assert!(units.iter().all(|unit| unit["kind"] != "settler"));
}

#[test]
fn a_poor_start_is_settled_at_once_instead_of_walking_to_equally_poor_land() {
    let mut definition = world(uniform(Terrain::Plain, Yields::default()), Vec::new());
    definition.city_center = Yields {
        food: 3,
        production: 2,
        gold: 1,
        ..Yields::default()
    };
    let decisions = rival_decisions(definition, RULES, 1);
    assert!(
        decisions
            .iter()
            .any(|decision| matches!(decision.order, Order::FoundCity { .. })),
        "{decisions:?}"
    );
}

#[test]
fn an_idle_worker_gives_way_to_a_settler_in_a_one_hex_corridor() {
    let mut tiles = uniform(Terrain::Mountain, Yields::default());
    for tile in tiles.values_mut() {
        if tile.at.row == 7 && tile.at.column < 14 || tile.at.column > 20 {
            tile.terrain = Terrain::Plain;
            tile.yields.food = 2;
        }
    }
    let mut definition = world(tiles, Vec::new());
    definition.settler.at = Hex { column: 22, row: 7 };
    let unit = |id, kind, column| UnitDefinition {
        id: UnitId(id),
        owner: RIVAL,
        kind,
        at: Hex { column, row: 7 },
    };
    definition.units = vec![
        unit(1, UnitKind::Settler, 2),
        unit(2, UnitKind::Settler, 4),
        unit(3, UnitKind::Worker, 5),
    ];
    let mut campaign = Campaign::new(definition);
    let end = campaign
        .run(12)
        .unwrap_or_else(|problem| campaign.fail("corridor", &problem));
    let founded = centers(&end, 1);
    assert_eq!(founded.len(), 2);
    assert!(founded[1].column > 5, "{founded:?}");
}

#[test]
fn a_settler_clears_a_whole_queue_of_workers_out_of_a_corridor() {
    let mut tiles = uniform(Terrain::Mountain, Yields::default());
    for tile in tiles.values_mut() {
        if tile.at.row == 7 && tile.at.column < 14 || tile.at.column > 20 {
            tile.terrain = Terrain::Plain;
            tile.yields.food = 2;
        }
    }
    let mut definition = world(tiles, Vec::new());
    definition.settler.at = Hex { column: 22, row: 7 };
    let unit = |id, kind, column| UnitDefinition {
        id: UnitId(id),
        owner: RIVAL,
        kind,
        at: Hex { column, row: 7 },
    };
    definition.units = vec![
        unit(1, UnitKind::Settler, 1),
        unit(2, UnitKind::Settler, 2),
        unit(3, UnitKind::Worker, 3),
        unit(4, UnitKind::Worker, 4),
        unit(5, UnitKind::Worker, 5),
    ];
    let mut campaign = Campaign::new(definition);
    let end = campaign
        .run(14)
        .unwrap_or_else(|problem| campaign.fail("queue", &problem));
    let founded = centers(&end, 1);
    assert_eq!(founded.len(), 2, "{founded:?}");
}

#[test]
fn a_settler_steps_aside_for_a_worker_trapped_where_it_wants_to_settle() {
    let at = |column, row| Hex { column, row };
    let mut tiles = uniform(Terrain::Mountain, Yields::default());
    for column in 3..=12 {
        let tile = tiles.get_mut(&at(column, 7)).unwrap();
        tile.terrain = Terrain::Plain;
        tile.yields.food = 2;
    }
    tiles.get_mut(&at(5, 8)).unwrap().terrain = Terrain::Plain;
    for shore in SIZE.hexes_within(at(3, 7), 2) {
        let tile = tiles.get_mut(&shore).unwrap();
        if tile.terrain == Terrain::Mountain {
            tile.terrain = Terrain::Coast;
            tile.yields.food = 4;
        }
    }
    for tile in tiles.values_mut().filter(|tile| tile.at.column > 18) {
        tile.terrain = Terrain::Plain;
    }
    let mut definition = world(tiles, Vec::new());
    definition.settler.at = at(22, 7);
    definition.cities = vec![CityDefinition::new(RIVAL, at(7, 7))];
    let unit = |id, kind, column| UnitDefinition {
        id: UnitId(id),
        owner: RIVAL,
        kind,
        at: at(column, 7),
    };
    definition.units = vec![unit(1, UnitKind::Settler, 4), unit(2, UnitKind::Worker, 3)];
    let mut campaign = Campaign::new(definition);
    let end = campaign
        .run(12)
        .unwrap_or_else(|problem| campaign.fail("pocket", &problem));
    assert_eq!(centers(&end, 1), [at(7, 7), at(3, 7)]);
}

#[test]
fn a_settler_goes_around_a_foreign_unit_it_can_no_longer_see() {
    let at = |column, row| Hex { column, row };
    let mut tiles = uniform(Terrain::Mountain, Yields::default());
    let short = (3..=12).map(|column| at(column, 7));
    let sides = (8..=11).flat_map(|row| [at(3, row), at(12, row)]);
    let long = (4..=11).map(|column| at(column, 11));
    for way in short.chain(sides).chain(long) {
        tiles.get_mut(&way).unwrap().terrain = Terrain::Plain;
    }
    for tile in tiles.values_mut().filter(|tile| tile.at.column > 12) {
        tile.terrain = Terrain::Plain;
        tile.yields.food = 4;
    }
    let mut definition = world(tiles, Vec::new());
    definition.city_center = Yields {
        food: 2,
        ..Yields::default()
    };
    definition.settler.at = at(23, 13);
    definition.cities = vec![CityDefinition::new(RIVAL, at(3, 7))];
    let unit = |owner, id, kind, at| UnitDefinition {
        id: UnitId(id),
        owner,
        kind,
        at,
    };
    definition.units = vec![
        unit(RIVAL, 1, UnitKind::Settler, at(4, 7)),
        unit(RIVAL, 2, UnitKind::Scout, at(14, 7)),
        unit(HUMAN, 2, UnitKind::Warrior, at(8, 7)),
    ];
    let mut game = Session::new(definition, RULES).unwrap();
    for _ in 0..30 {
        game.play(HUMAN, &Order::EndTurn).unwrap();
    }
    let founded = centers(&position(&game), 1);
    assert!(founded.len() == 2 && founded[1].column >= 12, "{founded:?}");
}

fn conceal_a_different_war_effort(definition: &mut WorldDefinition, distance: u32) {
    let rival = definition.units[2].at;
    let taken: BTreeSet<_> = definition.units.iter().map(|unit| unit.at).collect();
    let mut hidden = 0;
    for tile in &mut definition.map.tiles {
        let passable = tile.terrain.land_cost().is_some();
        if tile.at.distance(rival) < distance || !passable {
            continue;
        }
        tile.yields.gold += 3;
        tile.terrain = Terrain::Hill;
        if hidden < 6 && !taken.contains(&tile.at) {
            hidden += 1;
            definition.units.push(UnitDefinition {
                id: UnitId(100 + hidden),
                owner: HUMAN,
                kind: UnitKind::Warrior,
                at: tile.at,
            });
        }
    }
    assert_eq!(hidden, 6);
    definition.sources = vec!["furrows".into(), "guild_charter".into()];
}

#[test]
fn a_concealed_army_economy_and_landscape_never_change_a_hundred_rounds_of_decisions() {
    for seed in 0..3 {
        let quiet = walled(seed);
        let mut busy = quiet.clone();
        conceal_a_different_war_effort(&mut busy, 11);
        let mut idle = Session::new(quiet, RULES).unwrap();
        let mut active = Session::new(busy, RULES).unwrap();
        idle.start_trace();
        active.start_trace();
        let mut memory = Memory::default();
        while active.world().round() < LAST_ROUND {
            idle.play(HUMAN, &Order::EndTurn).unwrap();
            play_human(&mut active, &mut memory);
        }
        let ends = [position(&idle), position(&active)];
        assert_ne!(ends[0]["actors"][0], ends[1]["actors"][0]);
        assert!(centers(&ends[1], 0).len() > 1);
        let traces = [idle.take_trace(), active.take_trace()];
        assert_eq!(traces[0].len(), LAST_ROUND as usize - 1);
        for (quiet, busy) in traces[0].iter().zip(&traces[1]) {
            assert_eq!(quiet, busy, "seed {seed}");
        }
        assert_eq!(ends[0]["actors"][1], ends[1]["actors"][1]);
    }
}

fn rival_seat(definition: WorldDefinition) -> World {
    let content = sim::Content::load(RULES).unwrap();
    let mut world = World::new(&definition, content).unwrap();
    world.begin_turn(1, 1);
    world
}

#[test]
fn units_in_the_fog_change_nothing_until_the_move_that_reveals_them() {
    let mut revealed = 0;
    let mut long_hidden = 0;
    for seed in 0..20 {
        let quiet = frontier(seed);
        let mut busy = quiet.clone();
        conceal_a_different_war_effort(&mut busy, 11);
        let altered: Vec<_> = quiet
            .map
            .tiles
            .iter()
            .zip(&busy.map.tiles)
            .filter(|(before, after)| before != after)
            .map(|(tile, _)| tile.at)
            .collect();
        let mut worlds = [rival_seat(quiet), rival_seat(busy)];
        let mut memories = [Memory::default(), Memory::default()];
        'campaign: for next_round in 2..40 {
            let mut turns = memories.each_mut().map(Turn::new);
            loop {
                let seen = worlds.each_ref().map(World::observe);
                if seen[0] != seen[1] {
                    let known = &seen[1].map.tiles;
                    assert!(
                        altered.iter().any(|at| known.contains_key(at)),
                        "seed {seed} leaked"
                    );
                    revealed += 1;
                    break 'campaign;
                }
                let decisions: Vec<Decision> = turns
                    .iter_mut()
                    .zip(&worlds)
                    .map(|(turn, world)| turn.next(&seen[0], world.rulebook()))
                    .collect();
                assert_eq!(decisions[0], decisions[1], "seed {seed}");
                for world in &mut worlds {
                    world.apply(&decisions[0].order).unwrap();
                }
                if decisions[0].goal == Goal::Finish {
                    break;
                }
            }
            for world in &mut worlds {
                world.begin_turn(1, next_round);
            }
            long_hidden += u32::from(next_round == 3);
        }
    }
    assert!(revealed >= 10, "only {revealed} runs met the hidden units");
    assert!(
        long_hidden >= 15,
        "only {long_hidden} hid them for two rounds"
    );
}

#[test]
fn a_resumed_rival_remembers_its_plans_and_repeats_the_same_campaign() {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("rival-resume.json");
    let mut memory = Memory::default();
    let mut game = Session::new(frontier(5), RULES).unwrap();
    for checkpoint in [20, 30, 40, 50] {
        while game.world().round() < checkpoint {
            let events = play_human(&mut game, &mut memory);
            let [Event::TurnEnded { actor, .. }, Event::Settled(accounts)] = events.as_slice()
            else {
                panic!("the rival's turn leaked into {events:?}")
            };
            assert_eq!((*actor, accounts.actor), (HUMAN, HUMAN));
            assert_eq!(accounts.round, game.world().round());
        }
        game.save(&path).unwrap();
        let mut resumed = Session::load(&path, RULES).unwrap();
        assert_eq!(resumed.replay(RULES).unwrap(), game.world().observe());
        let mut recalled = memory.clone();
        resumed.start_trace();
        game.start_trace();
        while game.world().round() < checkpoint + 10 {
            play_human(&mut game, &mut memory);
            play_human(&mut resumed, &mut recalled);
        }
        assert_eq!(game.take_trace(), resumed.take_trace());
        assert_eq!(position(&game), position(&resumed));
    }

    let fresh = Session::new(frontier(5), RULES).unwrap();
    fresh.save(&path).unwrap();
    let mut data: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    data["payload"]["memories"] = json!({});
    data["checksum"] = json!(sim::fingerprint(&data["payload"]));
    std::fs::write(&path, data.to_string()).unwrap();
    let error = game.restore(&path, RULES).unwrap_err();
    assert!(error.contains("memories"), "{error}");
}

fn rival_decisions(definition: WorldDefinition, content: &str, rounds: u32) -> Vec<Decision> {
    let mut game = Session::new(definition, content).unwrap();
    game.start_trace();
    while game.world().round() <= rounds {
        game.play(HUMAN, &Order::EndTurn).unwrap();
    }
    let turns = game.take_trace();
    turns.into_iter().flat_map(|turn| turn.decisions).collect()
}

fn first(decisions: &[Decision], goal: Goal) -> &Decision {
    decisions
        .iter()
        .find(|decision| decision.goal == goal)
        .unwrap()
}

#[test]
fn research_and_production_follow_the_land_and_the_content_rather_than_names() {
    let fertile = uniform(
        Terrain::Plain,
        Yields {
            food: 2,
            ..Yields::default()
        },
    );
    let rugged = uniform(
        Terrain::Hill,
        Yields {
            food: 1,
            production: 1,
            ..Yields::default()
        },
    );
    let fertile = world(fertile, Vec::new());
    let rugged = world(rugged, Vec::new());
    for (definition, first_step) in [(&fertile, "furrows"), (&rugged, "stone_cutting")] {
        let decisions = rival_decisions(definition.clone(), RULES, 4);
        let Order::SetResearch { queue } = &first(&decisions, Goal::Research).order else {
            panic!("no research order")
        };
        assert_eq!(queue[0], first_step);
    }
    let usual = rival_decisions(fertile.clone(), RULES, 4);
    let mut content: Value = serde_json::from_str(RULES).unwrap();
    content["entries"]["observatory"] = json!({
        "source":{"building":{"cost":12}},
        "effects":[{"kind":{"yield":"science"},"amount":{"flat":9}}]
    });
    let changed = rival_decisions(fertile, &content.to_string(), 4);
    let built = |decisions: &[Decision]| match &first(decisions, Goal::Produce).order {
        Order::SetProduction { queue, .. } => queue.clone(),
        order => panic!("{order:?}"),
    };
    assert_ne!(built(&usual), ["observatory"]);
    assert_eq!(built(&changed), ["observatory"]);
}

fn lab(arguments: &[&Path]) -> Value {
    printed(common::lab().args(arguments).output().unwrap())
}

fn scenario() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/rival.json")
}

#[test]
fn a_script_of_human_orders_resumes_and_replays_around_the_computer_seat() {
    let save = Path::new(env!("CARGO_TARGET_TMPDIR")).join("rival-script.json");
    let [run, resume, replay, to, at, round] =
        ["run", "resume", "replay", "--save", "--at-round", "30"].map(Path::new);
    let full = lab(&[run, &scenario(), to, &save]);
    let end = &full.as_array().unwrap().last().unwrap()["outcome"]["observed"];
    assert_eq!(end["round"], 60);
    assert_eq!(&lab(&[replay, &save, &scenario()]), end);
    let prefix = lab(&[run, &scenario(), to, &save, at, round]);
    let played = prefix.as_array().unwrap().len();
    let tail = lab(&[resume, &save, &scenario()]);
    assert_eq!(
        tail.as_array().unwrap()[..],
        full.as_array().unwrap()[played..]
    );
}

#[test]
fn the_lab_trace_explains_one_settling_and_one_research_choice() {
    let trace = lab(&[Path::new("trace"), &scenario()]);
    let turns = trace.as_array().unwrap();
    let choice = |goal: &str| {
        turns
            .iter()
            .flat_map(|turn| turn["decisions"].as_array().unwrap())
            .find(|decision| decision["goal"] == goal)
            .unwrap()
    };
    let score = |choice: &Value| choice["score"].as_i64().unwrap();
    for (goal, factors) in [
        (
            "settle",
            ["early_yields", "later_yields", "turns"].as_slice(),
        ),
        ("research", ["yields", "unlocks", "cost"].as_slice()),
    ] {
        let decision = choice(goal);
        let options = decision["options"].as_array().unwrap();
        assert!(decision["considered"].as_u64().unwrap() >= options.len() as u64);
        assert!(options.len() > 1, "{decision}");
        assert!(options.is_sorted_by_key(|option| -score(option)));
        assert!(score(&options[0]) > score(options.last().unwrap()));
        for option in options {
            for factor in factors {
                assert!(option["factors"][factor].is_i64(), "{option}");
            }
        }
    }
    assert_eq!(choice("settle")["options"][0]["option"], "column 12, row 3");
    assert_eq!(choice("settle")["continued"], false);
    let founding = turns[0]["decisions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|decision| decision["order"]["found_city"].is_object())
        .unwrap();
    assert_eq!(founding["continued"], true);
    assert_eq!(founding["options"][0]["option"], "column 12, row 3");
    assert!(founding["considered"].as_u64().unwrap() > 1);
    assert!(turns.iter().all(|turn| turn["observation"].is_u64()));
}
