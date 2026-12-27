#[allow(dead_code)]
mod common;

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

use common::SHIPPED;
use rivals::{Memory, Turn, best_known_site};
use session::{Session, campaign};
use sim::{ActorId, Content, Hex, Observation, Order, Terrain, Yields};
use worldgen::{Plan, generate};

const SEEDS: u64 = 10;
const ROUNDS: u32 = 50;

#[derive(Default)]
struct Tally {
    empires: usize,
    changed: usize,
    finds_seen: usize,
    finds_that_changed_it: usize,
    turns: usize,
    turns_decided_by_a_find: usize,
    cities: usize,
    new_luxuries_owned: usize,
    ruins: usize,
}

fn finds(seen: &Observation) -> BTreeSet<Hex> {
    let tiles = seen.map.tiles.iter();
    let held = tiles.filter(|(_, it)| it.tile.resource.is_some() || it.tile.wonder.is_some());
    held.map(|(&at, _)| at).collect()
}

fn without(seen: &Observation, hidden: &BTreeSet<Hex>) -> Observation {
    let mut seen = seen.clone();
    for at in hidden {
        let tile = &mut seen.map.tiles.get_mut(at).unwrap().tile;
        tile.resource = None;
        if tile.wonder.take().is_some() {
            tile.yields = match tile.terrain {
                Terrain::Coast => Yields {
                    food: 1,
                    gold: 1,
                    ..Yields::default()
                },
                _ => Yields::default(),
            };
        }
    }
    seen
}

fn play(seed: u64, content: &Content) -> Tally {
    let world = generate(Plan::STANDARD, content, seed).unwrap();
    let ruins = world.map.tiles.iter().filter(|tile| tile.ruins).count();
    let mut definition = campaign(&world, content).unwrap();
    for rival in &mut definition.rivals {
        rival.computer = false;
    }
    let mut game = Session::new(definition, SHIPPED).unwrap();
    let empires = world.empires.len();
    let mut memories = vec![Memory::default(); empires];
    let mut known = vec![BTreeSet::new(); empires];
    let mut changed = BTreeSet::new();
    let mut tally = Tally {
        empires,
        ..Tally::default()
    };
    while game.world().round() <= ROUNDS {
        for (seat, memory) in memories.iter_mut().enumerate() {
            let actor = ActorId(seat as u32 + 1);
            let mut turn = Turn::new(memory);
            loop {
                let decision = turn.next(&game.world().observe(), game.world().rulebook());
                let ends = decision.order == Order::EndTurn;
                if ends {
                    break;
                }
                game.play(actor, &decision.order).unwrap();
            }
            let seen = game.world().observe();
            let book = game.world().rulebook();
            let all = finds(&seen);
            let new: BTreeSet<_> = all.difference(&known[seat]).copied().collect();
            if !seen.cities.is_empty() {
                let best = |seen: &Observation| best_known_site(seen, book, memory);
                let now = best(&seen);
                tally.finds_seen += new.len();
                if !new.is_empty() && now != best(&without(&seen, &new)) {
                    changed.insert(seat);
                    tally.finds_that_changed_it += 1;
                }
                tally.turns += 1;
                tally.turns_decided_by_a_find += usize::from(now != best(&without(&seen, &all)));
                known[seat] = all;
            }
            if game.world().round() == ROUNDS {
                tally.cities += seen.cities.len();
                let land = seen.cities.iter().flat_map(|city| &city.territory);
                let luxuries = land.filter_map(|at| seen.map.tiles[at].tile.resource);
                let is_luxury =
                    |it: &sim::Resource| book.resource_kind(*it) == Some(sim::ResourceKind::Luxury);
                let kinds: BTreeSet<_> = luxuries.filter(is_luxury).collect();
                tally.new_luxuries_owned += kinds.len();
            }
            game.play(actor, &Order::EndTurn).unwrap();
        }
    }
    let position = serde_json::to_value(game.world().position()).unwrap();
    let searched = position["searched_ruins"].as_array().map_or(0, Vec::len);
    tally.changed = changed.len();
    tally.ruins = searched * 100 / ruins;
    tally
}

#[test]
#[ignore = "plays 50 rounds on ten worlds; run in a release build"]
fn measure_how_often_a_find_changes_the_best_known_site() {
    let content = Content::load(SHIPPED).unwrap();
    let next = AtomicU64::new(1);
    let workers = thread::available_parallelism().map_or(1, |count| count.get());
    let tallies: Vec<_> = thread::scope(|scope| {
        let work = || {
            let mut tallies = Vec::new();
            loop {
                let seed = next.fetch_add(1, Ordering::Relaxed);
                if seed > SEEDS {
                    return tallies;
                }
                tallies.push(play(seed, &content));
            }
        };
        let workers: Vec<_> = (0..workers).map(|_| scope.spawn(work)).collect();
        let done = workers.into_iter().map(|worker| worker.join().unwrap());
        done.flatten().collect()
    });
    let sum = |value: fn(&Tally) -> usize| tallies.iter().map(value).sum::<usize>();
    let percent = |part, whole| part * 100 / whole;
    let empires = sum(|it| it.empires);
    println!(
        "empires whose best site a new find changed: {}%",
        percent(sum(|it| it.changed), empires)
    );
    println!(
        "turns on which a new find changed it, per empire: {:.1}",
        sum(|it| it.finds_that_changed_it) as f64 / empires as f64
    );
    println!(
        "finds seen per empire: {}",
        sum(|it| it.finds_seen) / empires
    );
    println!(
        "turns when the best site rests on a find: {}%",
        percent(sum(|it| it.turns_decided_by_a_find), sum(|it| it.turns))
    );
    println!(
        "round {ROUNDS}: {:.1} cities and {:.1} kinds of luxury per empire, {}% of ruins searched",
        sum(|it| it.cities) as f64 / empires as f64,
        sum(|it| it.new_luxuries_owned) as f64 / empires as f64,
        sum(|it| it.ruins) / tallies.len()
    );
    assert!(
        sum(|it| it.changed) * 2 >= empires,
        "finds rarely change a plan"
    );
}
