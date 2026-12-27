#[allow(dead_code)]
mod common;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use common::frontier::{HUMAN, play_human};
use common::{RULES, SHIPPED};
use rivals::{Memory, Turn};
use serde_json::{Value, json};
use session::{Session, campaign};
use sim::{CITY_SPACING, Content, Event, Hex, Order, Unresolved, WorldDefinition};
use worldgen::{Plan, generate};

const SEEDS: std::ops::RangeInclusive<u64> = 1..=5;
const EMPIRES: usize = 8;
const CITY_STATES: usize = 16;
const LAST_ROUND: u32 = 100;
const RESUMED_FROM: u32 = 90;
const LONGEST_WAIT: u32 = 10;
const WAITS_PER_SEED: u32 = 4;
const ROUNDS_BETWEEN_LOADS: u32 = 5;

struct Waiting {
    at: Hex,
    since: u32,
}

struct Campaign {
    game: Session,
    human: Memory,
    land: BTreeSet<Hex>,
    settlers: BTreeMap<(usize, u64), Waiting>,
}

fn definition(seed: u64) -> WorldDefinition {
    let content = Content::load(SHIPPED).unwrap();
    let world = generate(Plan::STANDARD, &content, seed).unwrap();
    campaign(&world, &content).unwrap()
}

fn position(game: &Session) -> Value {
    serde_json::to_value(game.world().position()).unwrap()
}

fn hex(value: &Value) -> Hex {
    serde_json::from_value(value.clone()).unwrap()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().unwrap()
}

fn saved_as(seed: u64) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("campaign-{seed}.json"))
}

fn neglected(unresolved: &[Unresolved]) -> Option<&Unresolved> {
    let mut unresolved = unresolved.iter();
    unresolved.find(|it| matches!(it, Unresolved::EmptyQueue { .. } | Unresolved::IdleResearch))
}

fn has_open_site(land: &BTreeSet<Hex>, seats: &[Value], from: Hex) -> bool {
    let cities = seats
        .iter()
        .flat_map(|seat| list(&seat["empire"]["cities"]));
    let cities: Vec<_> = cities.collect();
    let centers: Vec<_> = cities.iter().map(|city| hex(&city["at"])).collect();
    let owned = cities.iter().flat_map(|city| list(&city["territory"]));
    let owned: BTreeSet<_> = owned.map(hex).collect();
    let is_open = |at: Hex| {
        let mut centers = centers.iter();
        !owned.contains(&at) && centers.all(|center| center.distance(at) >= CITY_SPACING)
    };
    let mut reached = BTreeSet::from([from]);
    let mut pending = VecDeque::from([from]);
    while let Some(at) = pending.pop_front() {
        if is_open(at) {
            return true;
        }
        for to in Plan::STANDARD.size.neighbors(at) {
            if land.contains(&to) && reached.insert(to) {
                pending.push_back(to);
            }
        }
    }
    false
}

impl Campaign {
    fn new(seed: u64) -> Self {
        let mut game = Session::campaign(SHIPPED, seed).unwrap();
        game.start_trace();
        let tiles = definition(seed).map.tiles.into_iter();
        let land = tiles.filter(|tile| tile.terrain.land_cost().is_some());
        Self {
            game,
            human: Memory::default(),
            land: land.map(|tile| tile.at).collect(),
            settlers: BTreeMap::new(),
        }
    }

    fn play_round(&mut self) -> Result<(), String> {
        let round = self.game.world().round();
        let events = play_human(&mut self.game, &mut self.human);
        let Some(Event::TurnEnded { unresolved, .. }) = events.first() else {
            panic!("the turn ended with {events:?}")
        };
        if let Some(open) = neglected(unresolved) {
            return Err(format!("round {round}, seat 1: {open:?}"));
        }
        let turns = self.game.take_trace();
        assert_eq!(turns.len(), EMPIRES + CITY_STATES - 1);
        for turn in turns {
            let seat = turn.actor.0;
            if let Some(problem) = turn.cut_short {
                let order = &turn.decisions[turn.decisions.len() - 2].order;
                return Err(format!("round {round}, seat {seat}: {order:?}: {problem}"));
            }
            if let Some(open) = neglected(&turn.unresolved) {
                return Err(format!("round {round}, seat {seat}: {open:?}"));
            }
        }
        self.check_settlers()
    }

    fn check_settlers(&mut self) -> Result<(), String> {
        let round = self.game.world().round();
        let position = position(&self.game);
        let seats = list(&position["actors"]);
        for (seat, actor) in seats.iter().enumerate() {
            let units = list(&actor["exploration"]["view"]["units"]).iter();
            for unit in units.filter(|unit| unit["kind"] == "settler") {
                let id = (seat + 1, unit["id"].as_u64().unwrap());
                let at = hex(&unit["at"]);
                let waiting = self.settlers.entry(id);
                let waiting = waiting.or_insert(Waiting { at, since: round });
                if waiting.at != at {
                    *waiting = Waiting { at, since: round };
                }
                if round - waiting.since >= LONGEST_WAIT && has_open_site(&self.land, seats, at) {
                    return Err(format!("round {round}: settler {id:?} is stuck at {at}"));
                }
            }
        }
        Ok(())
    }

    fn play_until(&mut self, last_round: u32) -> Result<(), String> {
        while self.game.world().round() < last_round {
            self.play_round()?;
        }
        Ok(())
    }

    fn play_and_load_until(&mut self, last_round: u32, path: &Path) -> Result<(), String> {
        while self.game.world().round() < last_round {
            self.play_round()?;
            let round = self.game.world().round();
            if round.is_multiple_of(ROUNDS_BETWEEN_LOADS) {
                self.game.save(path).unwrap();
                Session::load(path, SHIPPED).map_err(|it| format!("round {round}: {it}"))?;
            }
        }
        Ok(())
    }
}

#[test]
fn a_seed_deals_every_seat_an_identity_of_its_own() {
    let mut deals = BTreeSet::new();
    for seed in SEEDS {
        let definition = definition(seed);
        let own = definition.civilization.clone();
        let rivals = definition.rivals.iter().map(|it| it.civilization.clone());
        let civilizations: Vec<_> = std::iter::once(own).chain(rivals).flatten().collect();
        let identities = definition.city_states.iter().map(|it| &it.identity);
        let identities: BTreeSet<_> = identities.collect();
        let distinct: BTreeSet<_> = civilizations.iter().collect();
        assert_eq!(
            (distinct.len(), identities.len()),
            (EMPIRES, CITY_STATES),
            "seed {seed}"
        );
        assert_eq!(definition, self::definition(seed));
        assert_eq!(Session::campaign(SHIPPED, seed).unwrap().seed(), seed);
        deals.insert(civilizations);
    }
    assert_eq!(deals.len(), SEEDS.count());
}

#[test]
fn a_setup_that_cannot_be_met_says_why() {
    let failed = |rules: &str| Session::campaign(rules, 3).err().unwrap();
    let error = failed(RULES);
    assert!(error.contains("seed 3") && error.contains("two kinds of luxury"));

    let mut rules: Value = serde_json::from_str(SHIPPED).unwrap();
    rules["entries"].as_object_mut().unwrap().remove("venice");
    let error = failed(&rules.to_string());
    assert_eq!(error, "the rules name 15 city-states and a world needs 16");
}

#[test]
fn every_seat_plays_a_hundred_rounds_and_a_resumed_game_matches() {
    let play = |seed| {
        let mut campaign = Campaign::new(seed);
        let path = saved_as(seed);
        let played = campaign.play_and_load_until(RESUMED_FROM, &path);
        let played = played.and_then(|()| {
            campaign.game.save(&path).unwrap();
            let mut resumed = Session::load(&path, SHIPPED).unwrap();
            let mut human = campaign.human.clone();
            resumed.start_trace();
            while resumed.world().round() < LAST_ROUND {
                campaign.play_round()?;
                play_human(&mut resumed, &mut human);
            }
            assert!(
                campaign.game.world().checkpoint(true) == resumed.world().checkpoint(true),
                "seed {seed}"
            );
            assert_eq!(campaign.game.notices(), resumed.notices());
            Ok(resumed)
        });
        let resumed = played.unwrap_or_else(|problem| {
            campaign.game.save(&path).unwrap();
            panic!("seed {seed}: {problem}; replay {}", path.display())
        });

        let position = position(&resumed);
        let seats = list(&position["actors"]);
        assert_eq!(seats.len(), EMPIRES + CITY_STATES);
        let mut cities = Vec::new();
        for (seat, actor) in seats.iter().enumerate() {
            let empire = &actor["empire"];
            let own = list(&empire["cities"]);
            let built = list(&empire["effects"]["buildings"]["1"]).len();
            let population = own[0]["population"].as_u64().unwrap();
            assert!(
                built >= 5 && population >= 3,
                "seed {seed}, seat {}: {built} buildings, {population} citizens",
                seat + 1
            );
            if seat >= EMPIRES {
                assert_eq!(own.len(), 1, "seed {seed}, seat {}", seat + 1);
            } else {
                cities.push(own.len());
            }
        }
        println!("seed {seed}: cities by empire {cities:?}");
        if seed == *SEEDS.start() {
            assert_eq!(resumed.replay(SHIPPED).unwrap(), resumed.world().observe());
        }
    };
    thread::scope(|scope| {
        for seed in SEEDS {
            scope.spawn(move || play(seed));
        }
    });
}

fn report(name: &str, mut times: Vec<Duration>) {
    times.sort();
    let rank = |percent: usize| times[(times.len() * percent).div_ceil(100) - 1].as_millis();
    println!(
        "{name}: {} times, median {} ms, p95 {} ms, slowest {} ms",
        times.len(),
        rank(50),
        rank(95),
        rank(100)
    );
}

#[test]
#[ignore = "takes half a minute; run alone in a release build"]
fn measure_the_wait_at_round_100() {
    let played: Vec<_> = thread::scope(|scope| {
        let runs = SEEDS.map(|seed| {
            scope.spawn(move || {
                let mut campaign = Campaign::new(seed);
                campaign.play_until(LAST_ROUND).unwrap();
                (campaign.game, campaign.human)
            })
        });
        let runs: Vec<_> = runs.collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    let mut setups = Vec::new();
    let mut waits = Vec::new();
    let mut autosaves = Vec::new();
    for (seed, (game, mut human)) in SEEDS.zip(played) {
        let began = Instant::now();
        Session::campaign(SHIPPED, seed).unwrap();
        setups.push(began.elapsed());

        let path = saved_as(seed);
        game.save(&path).unwrap();
        let mut game = Session::load(&path, SHIPPED).unwrap();
        game.enable_autosave(&path).unwrap();
        for _ in 0..WAITS_PER_SEED {
            let mut turn = Turn::new(&mut human);
            loop {
                let order = turn
                    .next(&game.world().observe(), game.world().rulebook())
                    .order;
                let ends = order == Order::EndTurn;
                let began = Instant::now();
                game.play(HUMAN, &order).unwrap();
                if ends {
                    waits.push(began.elapsed());
                    break;
                }
            }
            let began = Instant::now();
            game.save(&path).unwrap();
            autosaves.push(began.elapsed());
        }
        let size = std::fs::metadata(&path).unwrap().len();
        let round = game.world().round();
        println!("seed {seed}: round {round}, autosave {} KB", size / 1000);
    }
    report("making a world and its seats", setups);
    report("End Turn to the next human turn", waits);
    report("one autosave", autosaves);
}

#[test]
fn a_save_cannot_turn_one_seat_into_another() {
    let game = Session::campaign(SHIPPED, 1).unwrap();
    let path = saved_as(0);
    game.save(&path).unwrap();
    let saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let held = "/position/actors/8/empire/effects/acquired";
    let identity = &saved["payload"]["initial"]["city_states"][0]["identity"];
    assert_eq!(
        saved["payload"].pointer(held),
        Some(&json!({identity.as_str().unwrap(): 1}))
    );
    for (seat, acquired) in [
        (8, json!({})),
        (8, json!({"cutlery": 1})),
        (2, json!({"venice": 1})),
    ] {
        let mut forged = saved.clone();
        let held = format!("/position/actors/{seat}/empire/effects/acquired");
        *forged["payload"].pointer_mut(&held).unwrap() = acquired;
        forged["checksum"] = json!(sim::fingerprint(&forged["payload"]));
        std::fs::write(&path, forged.to_string()).unwrap();
        assert!(Session::load(&path, SHIPPED).is_err(), "seat {seat}");
    }
}
