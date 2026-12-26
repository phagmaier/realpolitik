use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU16;
use std::path::{Path, PathBuf};
use std::process::Command;

use rivals::{Choice, Decision, Goal, Memory, Turn};
use serde_json::{Value, json};
use session::Session;
use sim::{
    ActorId, Event, Hex, MapDefinition, MapSize, Order, RivalDefinition, Settler, Terrain,
    TileDefinition, UnitDefinition, UnitId, UnitKind, World, WorldDefinition, Yields,
};

const CONTENT: &str = include_str!("../../../content/rules.json");
const HUMAN: ActorId = ActorId(1);
const RIVAL: ActorId = ActorId(2);
const SIZE: MapSize = MapSize {
    columns: NonZeroU16::new(24).unwrap(),
    rows: NonZeroU16::new(14).unwrap(),
};
const LAST_ROUND: u32 = 100;
const LONGEST_WAIT: u32 = 10;
const LONGEST_SEARCH: u32 = 40;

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

fn whole_map() -> impl Iterator<Item = Hex> {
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
        yields,
        improvement: None,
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

fn world(tiles: BTreeMap<Hex, TileDefinition>, rivers: Vec<[Hex; 2]>) -> WorldDefinition {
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
    }
}

fn frontier(seed: u64) -> WorldDefinition {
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
        at,
        terrain,
        yields,
        improvement: None,
    };
    whole_map().map(|at| (at, tile(at))).collect()
}

fn play_human(game: &mut Session, memory: &mut Memory) -> Vec<Event> {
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
        let mut game = Session::new(definition.clone(), CONTENT).unwrap();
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
    let decisions = rival_decisions(definition, CONTENT, 1);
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
        let mut idle = Session::new(quiet, CONTENT).unwrap();
        let mut active = Session::new(busy, CONTENT).unwrap();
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
    let content = sim::Content::load(CONTENT).unwrap();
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
    let mut game = Session::new(frontier(5), CONTENT).unwrap();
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
        let mut resumed = Session::load(&path, CONTENT).unwrap();
        assert_eq!(resumed.replay(CONTENT).unwrap(), game.world().observe());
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

    let fresh = Session::new(frontier(5), CONTENT).unwrap();
    fresh.save(&path).unwrap();
    let mut data: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    data["payload"]["memories"] = json!({});
    data["checksum"] = json!(sim::fingerprint(&data["payload"]));
    std::fs::write(&path, data.to_string()).unwrap();
    let error = game.restore(&path, CONTENT).unwrap_err();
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
        let decisions = rival_decisions(definition.clone(), CONTENT, 4);
        let Order::SetResearch { queue } = &first(&decisions, Goal::Research).order else {
            panic!("no research order")
        };
        assert_eq!(queue[0], first_step);
    }
    let usual = rival_decisions(fertile.clone(), CONTENT, 4);
    let mut content: Value = serde_json::from_str(CONTENT).unwrap();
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
    let output = Command::new(env!("CARGO_BIN_EXE_lab"))
        .args(arguments)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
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
