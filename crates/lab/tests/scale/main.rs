mod clock;
mod roads;
mod world;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::hint::black_box;
use std::path::{Path, PathBuf};

use clock::Clock;
use rivals::{Memory, Turn};
use roads::{Network, lay_roads, lets_through};
use session::Session;
use sim::{ActorId, CITY_SPACING, Event, Order, World, fingerprint};
use world::{
    CITY_STATES, EMPIRES, HUMAN, Holdings, Land, ROUND, SEED, definition, is_city_state,
    play_human_orders, write_save, write_save_with_history,
};

const WAITS: usize = 20;
const ORDER_LIMIT: usize = 4096;
const REPEATS: usize = 20;

fn path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("scale-{name}.json"))
}

fn opened(name: &str, holdings: &Holdings) -> (PathBuf, Session) {
    let save = path(name);
    write_save(&save, holdings);
    let game = Session::load(&save, &holdings.rules).unwrap();
    (save, game)
}

#[test]
fn the_synthetic_world_has_the_size_the_task_names() {
    let land = Land::new();
    assert_eq!(land.tiles.len(), 80 * 52);
    assert_eq!(definition(&land).units.len(), 400);
    for (index, site) in land.sites.iter().enumerate() {
        let others = &land.sites[index + 1..];
        assert!(
            others
                .iter()
                .all(|other| other.at.distance(site.at) >= CITY_SPACING)
        );
    }
    let seats = (1..=EMPIRES + CITY_STATES).map(ActorId);
    let cities: Vec<_> = seats.map(|seat| land.centers(seat).len()).collect();
    assert_eq!(cities[..8], [12; 8]);
    assert_eq!(cities[8..], [1; 16]);

    for holdings in [Holdings::late_game(), Holdings::first_cities()] {
        let (_, game) = opened("size", &holdings);
        let seen = game.world().observe();
        assert_eq!((seen.round, seen.cities.len()), (ROUND, 12));
        assert_eq!((seen.map.units.len(), seen.map.tiles.len()), (46, 80 * 52));
    }
    let (_, game) = opened("size", &Holdings::late_game());
    let effects = serde_json::to_value(game.world().effects()).unwrap();
    let built = effects["buildings"].as_object().unwrap().values();
    let kinds: BTreeSet<_> = built
        .flat_map(|city| city.as_array().unwrap())
        .map(|id| id.as_str().unwrap())
        .collect();
    let empire_wide = effects["acquired"].as_object().unwrap().len();
    assert_eq!(empire_wide + kinds.len(), 200);
}

#[test]
fn every_seat_ends_its_own_turn_and_a_resumed_game_plays_the_same_round() {
    let holdings = Holdings::late_game();
    let (save, mut game) = opened("resume", &holdings);
    game.start_trace();
    game.play(HUMAN, &Order::EndTurn).unwrap();
    println!(
        "scale {} {:016x}",
        game.world().round(),
        fingerprint(&game.world().position())
    );
    let turns = game.take_trace();
    assert_eq!(turns.len(), (EMPIRES + CITY_STATES) as usize - 1);
    for turn in turns {
        assert_eq!(turn.cut_short, None, "actor {}", turn.actor.0);
    }

    game.save(&save).unwrap();
    let mut resumed = Session::load(&save, &holdings.rules).unwrap();
    for game in [&mut game, &mut resumed] {
        game.play(HUMAN, &Order::EndTurn).unwrap();
    }
    assert!(game.world().checkpoint(true) == resumed.world().checkpoint(true));
    assert_eq!(game.notices(), resumed.notices());
}

#[test]
fn stand_in_roads_join_every_city_until_foreign_links_close() {
    let land = Land::new();
    let network = Network::derive(&land, lay_roads(&land));
    let capital = land.centers(HUMAN)[0];
    let open = network.routes(capital, |_| true);
    for site in &land.sites {
        let route = &open[&site.at];
        let costs = route.links.iter().map(|&link| network.links[link].cost);
        assert_eq!(costs.sum::<u32>(), route.cost);
        assert!(route.cost >= capital.distance(site.at));
    }
    let closed = network.routes(capital, |controller| controller == HUMAN);
    assert!(land.centers(HUMAN).iter().all(|at| closed.contains_key(at)));
    assert!(closed.len() < open.len());
}

fn hand_over(world: &mut World, clock: &mut Clock) {
    let seats = (EMPIRES + CITY_STATES) as usize;
    let next = (world.seat() + 1) % seats;
    let round = world.round() + u32::from(next == 0);
    let ended = clock.time("end turn: list open decisions", || {
        world.apply(&Order::EndTurn).unwrap()
    });
    clock.seat = if is_city_state(ActorId(next as u32 + 1)) {
        "city-state stand-ins"
    } else {
        "empires"
    };
    let settlement = clock.time("start turn: sight and settlement", || {
        world.begin_turn(next, round)
    });
    clock.time("record the order", || {
        black_box(world.checkpoint(next == 0));
        black_box(fingerprint(&(ended, Event::Settled(settlement))));
    });
}

fn rivals_move(
    world: &mut World,
    memories: &mut BTreeMap<ActorId, Memory>,
    clock: &mut Clock,
) -> usize {
    let mut most_orders = 0;
    clock.seat = "empires";
    hand_over(world, clock);
    while world.seat() != 0 {
        let mut turn = Turn::new(memories.entry(world.map().actor).or_default());
        for orders in 1.. {
            let seen = clock.time("observe", || world.observe());
            let decision = clock.decide(|| turn.next(&seen, world.rulebook()));
            clock.time("observe", || drop(seen));
            most_orders = most_orders.max(orders);
            if decision.order == Order::EndTurn {
                break;
            }
            let events = clock.time("apply the order", || world.apply(&decision.order).unwrap());
            clock.time("record the order", || {
                black_box(world.checkpoint(false));
                black_box(fingerprint(&events));
            });
        }
        hand_over(world, clock);
    }
    most_orders
}

fn measure_single_steps(world: &World, clock: &mut Clock) {
    clock.time("one settlement, 12 cities", || world.preview_settlement());
    let map = world.map();
    let step = map.units.iter().find_map(|unit| {
        let reachable = map.reachable(unit.id).unwrap();
        let near = reachable.iter().find(|step| step.at.distance(unit.at) == 1);
        near.map(|step| Order::Move {
            unit: unit.id,
            path: vec![step.at],
        })
    });
    let mut moved = world.clone();
    clock.time("one step and its sight update", || {
        moved.apply(&step.unwrap()).unwrap()
    });
    clock.time("one observation", || world.observe());
    clock.time("one order's checkpoint", || world.checkpoint(false));
}

fn measure_stand_in_connections(clock: &mut Clock) {
    let land = Land::new();
    let roads = lay_roads(&land);
    let network = Network::derive(&land, roads.clone());
    println!(
        "stand-in roads: {} hexes, {} links",
        network.roads.len(),
        network.links.len()
    );
    for _ in 0..REPEATS {
        let roads = roads.clone();
        clock.time("stand-in: derive every link", || {
            Network::derive(&land, roads)
        });
        for traveler in (1..=EMPIRES).map(ActorId) {
            let capital = land.centers(traveler)[0];
            clock.time("stand-in: route one empire", || {
                network.routes(capital, |controller| lets_through(traveler, controller))
            });
        }
    }
}

#[test]
#[ignore = "takes two minutes; run alone in a release build"]
fn measure_late_waits() {
    let holdings = Holdings::late_game();
    let save = path("measure");
    write_save_with_history(&save, &holdings);
    let mut singles = Clock::default();
    let mut game = singles.time("load the save", || {
        Session::load(&save, &holdings.rules).unwrap()
    });
    let autosave = path("autosave");
    game.enable_autosave(&autosave).unwrap();
    let mut mirror = game.world().clone();
    let mut memories = BTreeMap::new();
    let mut human = Memory::default();
    let mut waits = Clock::default();
    let mut systems = Clock::default();
    let mut most_orders = 0;
    for _ in 0..WAITS {
        for order in play_human_orders(&mut game, &mut human) {
            mirror.apply(&order).unwrap();
        }
        waits.time("End Turn to the next human turn", || {
            game.play(HUMAN, &Order::EndTurn).unwrap()
        });
        singles.time("one autosave", || game.save(&autosave).unwrap());
        most_orders = most_orders.max(rivals_move(&mut mirror, &mut memories, &mut systems));
        systems.next_wait();
        assert!(game.world().checkpoint(true) == mirror.checkpoint(true));
        measure_single_steps(&mirror, &mut singles);
    }
    assert!(most_orders < ORDER_LIMIT);

    println!(
        "seed {SEED}, rounds {ROUND} to {}, autosave {} MB, at most {most_orders} orders in a turn",
        game.world().round(),
        fs::metadata(&autosave).unwrap().len() / 1_000_000
    );
    measure_stand_in_connections(&mut singles);
    waits.report_calls();
    systems.report_waits();
    singles.report_calls();
}
