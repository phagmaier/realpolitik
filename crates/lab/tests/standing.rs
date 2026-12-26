#[allow(dead_code)]
mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::RULES;
use rivals::{Goal, Memory, Turn};
use serde_json::{Value, json};
use session::{Committed, Halted, Instruction, News, Session, Standing};
use sim::{
    ActorId, Event, Hex, Improvement, Moves, Observation, Order, Refusal, Unit, UnitId, UnitKind,
    Unresolved,
};

const HUMAN: ActorId = ActorId(1);
const RIVAL: ActorId = ActorId(2);
const SETTLER: UnitId = UnitId(1);
const WARRIOR: UnitId = UnitId(2);
const SECOND: UnitId = UnitId(3);

fn at(column: u16) -> Hex {
    Hex { column, row: 0 }
}

fn unit(owner: ActorId, id: UnitId, kind: &str, at: Hex) -> Value {
    json!({"owner":owner,"id":id,"kind":kind,"at":at})
}

fn plains(rows: u16, tiles: Value, units: &[Value]) -> Value {
    json!({
        "map":{"columns":12,"rows":rows,"tiles":tiles},
        "city_center":{"food":2}, "buildings":[],
        "settler":{"id":SETTLER,"at":at(0)},
        "rivals":[{"actor":RIVAL}],
        "units":units
    })
}

fn open(world: Value) -> Session {
    Session::new(serde_json::from_value(world).unwrap(), RULES).unwrap()
}

fn with_warrior(rows: u16, tiles: Value, others: &[Value]) -> Session {
    let mut units = vec![unit(HUMAN, WARRIOR, "warrior", at(0))];
    units.extend_from_slice(others);
    open(plains(rows, tiles, &units))
}

fn rival_warrior(column: u16) -> Value {
    unit(RIVAL, UnitId(1), "warrior", at(column))
}

fn instruct(game: &mut Session, unit: UnitId, order: Option<Standing>) -> Committed {
    game.instruct(Instruction { unit, order }).unwrap()
}

fn send(game: &mut Session, unit: UnitId, column: u16) -> Committed {
    instruct(game, unit, Some(Standing::GoTo(at(column))))
}

fn next_turn(game: &mut Session) -> Committed {
    game.play(HUMAN, &Order::EndTurn).unwrap();
    game.play(RIVAL, &Order::EndTurn).unwrap()
}

fn find(game: &Session, id: UnitId) -> Unit {
    *game.world().map().unit(id).unwrap()
}

fn column(game: &Session, id: UnitId) -> u16 {
    find(game, id).at.column
}

fn is_waiting(game: &Session, id: UnitId) -> bool {
    let idle = [
        Unresolved::IdleUnit { unit: id },
        Unresolved::IdleSettler { settler: id },
    ];
    let open = game.unresolved_decisions();
    idle.iter().any(|decision| open.contains(decision))
}

fn stopped(unit: UnitId, reason: Refusal) -> Vec<Halted> {
    vec![Halted { unit, reason }]
}

#[test]
fn a_long_walk_carries_on_each_turn_and_ends_on_arrival() {
    let mut game = with_warrior(1, json!([]), &[]);
    send(&mut game, WARRIOR, 8);
    assert_eq!(column(&game, WARRIOR), 3);
    for reached in [6, 8] {
        assert_eq!(
            game.standing()[&WARRIOR],
            Standing::GoTo(at(8)),
            "until it arrives"
        );
        let turn = next_turn(&mut game);
        assert_eq!(turn.halted, []);
        assert_eq!(column(&game, WARRIOR), reached);
    }
    assert!(game.standing().is_empty());
    assert_eq!(find(&game, WARRIOR).movement, Moves::whole(1));
    assert!(is_waiting(&game, WARRIOR));
}

#[test]
fn a_rival_in_the_only_way_makes_the_unit_stop_and_ask_with_all_its_movement() {
    let mut game = with_warrior(1, json!([]), &[rival_warrior(7)]);
    send(&mut game, WARRIOR, 8);
    assert_eq!(next_turn(&mut game).halted, []);
    assert_eq!(column(&game, WARRIOR), 6);
    let turn = next_turn(&mut game);
    assert_eq!(turn.halted, stopped(WARRIOR, Refusal::Occupied(at(7))));
    assert_eq!(column(&game, WARRIOR), 6);
    assert_eq!(find(&game, WARRIOR).movement, Moves::whole(3));
    assert!(game.standing().is_empty());
    assert!(is_waiting(&game, WARRIOR));
}

#[test]
fn a_rival_with_a_way_round_does_not_stop_the_walk() {
    let mut game = with_warrior(2, json!([]), &[rival_warrior(7)]);
    send(&mut game, WARRIOR, 8);
    for reached in [6, 8] {
        assert_eq!(next_turn(&mut game).halted, []);
        assert_eq!(find(&game, WARRIOR).at, at(reached));
    }
}

#[test]
fn a_unit_going_round_a_rival_does_not_turn_back_once_the_rival_is_out_of_sight() {
    let ridge: Vec<_> = (1..=10)
        .map(|column| json!({"at":Hex { column, row: 1 },"terrain":"mountain"}))
        .collect();
    let mut game = with_warrior(3, json!(ridge), &[rival_warrior(4)]);
    send(&mut game, WARRIOR, 11);
    assert_eq!(column(&game, WARRIOR), 3);
    let save = file("detour");
    let mut turns = 0;
    while find(&game, WARRIOR).at != at(11) {
        game.save(&save).unwrap();
        game.restore(&save, RULES).unwrap();
        assert_eq!(next_turn(&mut game).halted, []);
        turns += 1;
        assert!(turns < 12, "still at {}", find(&game, WARRIOR).at);
    }
}

#[test]
fn a_rival_met_in_mid_step_stops_the_walk_where_it_was_met() {
    let mut game = with_warrior(1, json!([]), &[rival_warrior(3)]);
    let walk = send(&mut game, WARRIOR, 8);
    assert_eq!(walk.halted, stopped(WARRIOR, Refusal::Occupied(at(3))));
    assert_eq!(column(&game, WARRIOR), 2);
    assert_eq!(find(&game, WARRIOR).movement, Moves::whole(1));
    assert!(is_waiting(&game, WARRIOR));
}

#[test]
fn slower_or_closed_land_is_walked_round_without_asking() {
    let rough = json!([
        {"at":at(2),"terrain":"hill"},
        {"at":at(4),"terrain":"mountain"},
        {"at":at(6),"terrain":"woodland"}
    ]);
    let mut game = with_warrior(2, rough, &[]);
    send(&mut game, WARRIOR, 8);
    let mut turns = 0;
    while find(&game, WARRIOR).at != at(8) {
        assert_eq!(next_turn(&mut game).halted, []);
        turns += 1;
        assert!(turns < 6, "stuck at {}", find(&game, WARRIOR).at);
    }
    let closed = json!([{"at":at(4),"terrain":"mountain"}]);
    let mut game = with_warrior(1, closed, &[]);
    send(&mut game, WARRIOR, 8);
    let turn = next_turn(&mut game);
    assert_eq!(turn.halted, stopped(WARRIOR, Refusal::NoKnownWay(at(8))));
    assert_eq!(find(&game, WARRIOR).movement, Moves::whole(3));
}

#[test]
fn units_walking_in_line_wait_for_each_other_but_not_for_one_that_stays() {
    let ahead = unit(HUMAN, SECOND, "warrior", at(1));
    let mut game = with_warrior(1, json!([]), std::slice::from_ref(&ahead));
    send(&mut game, WARRIOR, 9);
    assert_eq!(column(&game, WARRIOR), 0, "the way is closed for now");
    send(&mut game, SECOND, 10);
    for reached in [[3, 7], [6, 10], [9, 10]] {
        assert_eq!(next_turn(&mut game).halted, []);
        assert_eq!([WARRIOR, SECOND].map(|id| column(&game, id)), reached);
    }

    let tired = unit(HUMAN, SECOND, "warrior", at(4));
    let mut game = with_warrior(1, json!([]), &[tired]);
    let back = Order::Move {
        unit: SECOND,
        path: [3, 2, 1].map(at).to_vec(),
    };
    game.play(HUMAN, &back).unwrap();
    send(&mut game, SECOND, 10);
    send(&mut game, WARRIOR, 9);
    assert_eq!([WARRIOR, SECOND].map(|id| column(&game, id)), [0, 1]);
    assert_eq!(next_turn(&mut game).halted, []);
    assert_eq!([WARRIOR, SECOND].map(|id| column(&game, id)), [3, 4]);

    let mut game = with_warrior(1, json!([]), &[ahead]);
    send(&mut game, WARRIOR, 9);
    instruct(&mut game, SECOND, Some(Standing::Sleep));
    let turn = next_turn(&mut game);
    assert_eq!(turn.halted, stopped(WARRIOR, Refusal::Occupied(at(1))));
    assert_eq!(game.standing()[&SECOND], Standing::Sleep);

    let sleeper = unit(HUMAN, SECOND, "warrior", at(5));
    let mut game = with_warrior(1, json!([]), &[sleeper]);
    send(&mut game, WARRIOR, 9);
    instruct(&mut game, SECOND, Some(Standing::Sleep));
    let turn = next_turn(&mut game);
    assert_eq!(turn.halted, stopped(WARRIOR, Refusal::Occupied(at(5))));
    assert_eq!(
        find(&game, WARRIOR).movement,
        Moves::whole(2),
        "it asks at once"
    );
}

#[test]
fn orders_by_hand_replace_a_standing_order_unless_they_are_refused() {
    let step = |column| Order::Move {
        unit: WARRIOR,
        path: vec![at(column)],
    };
    let mut game = with_warrior(1, json!([]), &[]);
    send(&mut game, WARRIOR, 8);
    game.play(HUMAN, &step(4)).unwrap_err();
    assert_eq!(game.standing()[&WARRIOR], Standing::GoTo(at(8)));
    send(&mut game, WARRIOR, 0);
    assert_eq!(game.standing()[&WARRIOR], Standing::GoTo(at(0)));
    next_turn(&mut game);
    assert_eq!(column(&game, WARRIOR), 0);

    next_turn(&mut game);
    send(&mut game, WARRIOR, 8);
    next_turn(&mut game);
    instruct(&mut game, WARRIOR, None);
    next_turn(&mut game);
    assert_eq!(column(&game, WARRIOR), 6, "canceled");
    assert!(is_waiting(&game, WARRIOR));

    instruct(&mut game, WARRIOR, Some(Standing::Sleep));
    assert!(!is_waiting(&game, WARRIOR));
    game.play(HUMAN, &step(7)).unwrap();
    assert!(is_waiting(&game, WARRIOR), "a move wakes it");

    instruct(&mut game, SETTLER, Some(Standing::Sleep));
    let found = Order::FoundCity { settler: SETTLER };
    game.play(HUMAN, &found).unwrap();
    assert!(game.standing().is_empty());
}

#[test]
fn a_busy_worker_sets_off_when_its_work_is_done() {
    let mut world = plains(1, json!([]), &[unit(HUMAN, WARRIOR, "worker", at(1))]);
    world["sources"] = json!(["furrows"]);
    let mut game = open(world);
    let found = Order::FoundCity { settler: SETTLER };
    game.play(HUMAN, &found).unwrap();
    let farm = Order::Improve {
        worker: WARRIOR,
        improvement: Improvement::named("farm"),
    };
    game.play(HUMAN, &farm).unwrap();
    send(&mut game, WARRIOR, 9);
    while !game.world().observe().projects.is_empty() {
        assert_eq!(column(&game, WARRIOR), 1);
        assert_eq!(next_turn(&mut game).halted, []);
    }
    assert_eq!(column(&game, WARRIOR), 4);
}

#[test]
fn an_impossible_destination_is_refused_and_changes_nothing() {
    let coast = json!([{"at":at(1),"terrain":"coast"}]);
    let mut game = with_warrior(1, coast, &[]);
    let before = game.world().observe();
    let beyond = Hex { column: 0, row: 1 };
    for (unit, to, reason) in [
        (WARRIOR, at(0), Refusal::AlreadyThere),
        (WARRIOR, at(1), Refusal::Impassable(at(1))),
        (WARRIOR, at(5), Refusal::NoKnownWay(at(5))),
        (WARRIOR, beyond, Refusal::OffTheMap(beyond)),
        (SECOND, at(5), Refusal::NoSuchUnit(SECOND)),
    ] {
        let order = Some(Standing::GoTo(to));
        let refusal = game.instruct(Instruction { unit, order }).unwrap_err();
        assert_eq!(refusal, reason);
    }
    game.play(HUMAN, &Order::EndTurn).unwrap();
    let sleep = Instruction {
        unit: WARRIOR,
        order: Some(Standing::Sleep),
    };
    assert_eq!(game.instruct(sleep).unwrap_err(), Refusal::NotYourTurn);
    game.play(RIVAL, &Order::EndTurn).unwrap();
    assert!(game.standing().is_empty());
    assert_eq!(game.world().map().units, before.map.units);
}

#[test]
fn a_unit_with_a_standing_order_is_not_reported_as_waiting() {
    let mut game = with_warrior(1, json!([]), &[]);
    instruct(&mut game, WARRIOR, Some(Standing::Sleep));
    let mut ended = game.play(HUMAN, &Order::EndTurn).unwrap();
    let Event::TurnEnded { unresolved, .. } = ended.events.remove(0) else {
        panic!("{ended:?}");
    };
    assert_eq!(unresolved, [Unresolved::IdleSettler { settler: SETTLER }]);
}

fn walk_seen(rival_at: Hex) -> Vec<(Committed, Observation)> {
    let rival = unit(RIVAL, UnitId(1), "warrior", rival_at);
    let mut game = with_warrior(2, json!([]), &[rival]);
    let first = send(&mut game, WARRIOR, 9);
    let mut seen = vec![(first, game.world().observe())];
    for _ in 0..2 {
        let turn = next_turn(&mut game);
        seen.push((turn, game.world().observe()));
    }
    seen
}

#[test]
fn what_is_out_of_sight_never_changes_a_step() {
    let near = walk_seen(at(7));
    let far = walk_seen(at(11));
    let moves = |turn: &(Committed, Observation)| turn.0.events.clone();
    assert_eq!(near[0].1, far[0].1);
    assert_eq!(moves(&near[0]), moves(&far[0]));
    assert_eq!(moves(&near[1]), moves(&far[1]));
    assert_ne!(near[1].1.map.contacts, far[1].1.map.contacts);
    assert_ne!(moves(&near[2]), moves(&far[2]));
}

fn file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("standing-{name}.json"))
}

fn lab(arguments: &[&str], files: &[&Path]) -> Result<Value, String> {
    let (command, options) = arguments.split_first().unwrap();
    let output = common::lab()
        .arg(command)
        .args(files)
        .args(options)
        .output()
        .unwrap();
    if output.status.success() {
        Ok(serde_json::from_slice(&output.stdout).unwrap())
    } else {
        Err(String::from_utf8(output.stderr).unwrap())
    }
}

fn walk_script(destination: u16) -> Value {
    let units = [unit(HUMAN, WARRIOR, "warrior", at(0))];
    let walk = json!({"unit":WARRIOR,"order":{"go_to":at(destination)}});
    json!({
        "world": plains(1, json!([]), &units),
        "steps": [
            {"standing":{"unit":SETTLER,"order":"sleep"}},
            {"standing":walk},
            {"standing":{"unit":9,"order":"sleep"}},
            {"order":"end_turn"}, {"order":"end_turn"},
            "standing_orders",
            {"order":"end_turn"}, {"order":"end_turn"},
            "standing_orders",
            {"standing":{"unit":SETTLER,"order":null}},
            "standing_orders",
            "observe"
        ]
    })
}

#[test]
fn a_script_continues_from_a_save_in_the_middle_of_a_walk_and_replays() {
    let [script, other, save] = ["script", "other", "walk"].map(file);
    fs::write(&script, walk_script(8).to_string()).unwrap();
    let full = lab(&["run"], &[&script]).unwrap();
    let full = full.as_array().unwrap();
    let orders = |index: usize| &full[index]["outcome"]["standing_orders"];
    assert_eq!(*orders(5), json!({"1":"sleep","2":{"go_to":at(8)}}));
    assert_eq!(*orders(8), json!({"1":"sleep"}));
    assert_eq!(*orders(10), json!({}));
    assert_eq!(full[2]["outcome"]["refused"], "you have no unit 9");

    let to_file = ["run", "--save", save.to_str().unwrap()];
    let halfway = [&to_file[..], &["--at-round", "2"]].concat();
    let prefix = lab(&halfway, &[&script]).unwrap();
    let played = prefix.as_array().unwrap().len();
    assert_eq!(prefix.as_array().unwrap(), &full[..played]);
    let rest = lab(&["resume"], &[&save, &script]).unwrap();
    assert_eq!(rest.as_array().unwrap(), &full[played..]);

    lab(&to_file, &[&script]).unwrap();
    let last = &full[11]["outcome"]["observed"];
    assert_eq!(&lab(&["replay"], &[&save, &script]).unwrap(), last);
    let compared = |change: &dyn Fn(&mut Vec<Value>)| {
        let mut changed = walk_script(8);
        change(changed["steps"].as_array_mut().unwrap());
        fs::write(&other, changed.to_string()).unwrap();
        lab(&["replay"], &[&save, &other]).unwrap_err()
    };
    let farther = json!({"go_to":at(9)});
    let changed = compared(&|steps| steps[1]["standing"]["order"] = farther.clone());
    let missing = compared(&|steps| drop(steps.remove(9)));
    let extra = compared(&|steps| steps.push(steps[1].clone()));
    let early = compared(&|steps| steps.swap(2, 3));
    for (problem, parts) in [
        (
            changed,
            ["unit 2 after order 0", "standing.order.go_to.column"],
        ),
        (missing, ["unit 1 after order ", "missing order"]),
        (extra, ["order ", "unexpected"]),
        (early, ["unit 9 after order 1", "step"]),
    ] {
        let named = parts.iter().all(|part| problem.contains(part));
        assert!(named, "{problem} should name {parts:?}");
    }
}

#[test]
fn a_script_must_say_what_a_standing_step_does() {
    let mut script = walk_script(8);
    script["steps"][0]["standing"] = json!({"unit":SETTLER});
    let path = file("vague");
    fs::write(&path, script.to_string()).unwrap();
    let problem = lab(&["run"], &[&path]).unwrap_err();
    assert!(
        problem.contains("steps[0]") && problem.contains("order"),
        "{problem}"
    );
}

#[test]
fn an_autosave_holds_the_steps_taken_as_the_turn_opened() {
    let save = file("autosave");
    let mut game = with_warrior(1, json!([]), &[rival_warrior(7)]);
    instruct(&mut game, SETTLER, Some(Standing::Sleep));
    send(&mut game, WARRIOR, 8);
    game.enable_autosave(&save).unwrap();
    next_turn(&mut game);
    let mut loaded = Session::load(&save, RULES).unwrap();
    assert_eq!(column(&loaded, WARRIOR), 6);
    assert_eq!(loaded.standing(), game.standing());
    assert!(!is_waiting(&loaded, SETTLER), "loading wakes nobody");
    let [stayed, came_back] = [&mut game, &mut loaded].map(next_turn);
    assert_eq!(stayed.events, came_back.events);
    assert_eq!(stayed.halted, came_back.halted);
    assert_eq!(
        loaded.replay(RULES).unwrap(),
        game.world().observe(),
        "the steps replay as ordinary orders"
    );
}

#[test]
fn an_autosave_includes_the_reason_a_standing_order_just_stopped() {
    let save = file("autosave-halt");
    let mut game = with_warrior(1, json!([]), &[rival_warrior(5)]);
    send(&mut game, WARRIOR, 8);
    game.enable_autosave(&save).unwrap();
    next_turn(&mut game);
    let loaded = Session::load(&save, RULES).unwrap();
    let last = loaded.notices().last().unwrap();
    assert_eq!((last.round, last.at), (2, at(4)));
    assert_eq!(
        last.kind,
        News::Halted {
            unit: WARRIOR,
            kind: UnitKind::Warrior,
            reason: Refusal::Occupied(at(5)),
        }
    );
    assert_eq!(loaded.notices(), game.notices());
    assert_eq!(loaded.replay(RULES).unwrap(), game.world().observe());
}

#[test]
fn foreign_travel_never_bridges_a_gap_in_sight() {
    let units = [
        unit(HUMAN, SECOND, "warrior", at(3)),
        unit(RIVAL, SETTLER, "scout", at(0)),
    ];
    let mut world = plains(2, json!([]), &units);
    world["settler"]["at"]["row"] = json!(1);
    world["units"][0]["at"]["row"] = json!(1);
    let mut game = open(world);
    game.play(HUMAN, &Order::EndTurn).unwrap();
    let order = Order::Move {
        unit: SETTLER,
        path: (1..=4).map(at).collect(),
    };
    let movement = game.play(RIVAL, &order).unwrap();
    let paths: Vec<_> = movement
        .travel
        .iter()
        .map(|leg| leg.path.as_slice())
        .collect();
    assert_eq!(paths, [&[at(0), at(1)], &[at(3), at(4)]]);
}

#[test]
fn a_save_with_a_standing_order_for_nobody_is_refused() {
    let save = file("nobody");
    let mut game = with_warrior(1, json!([]), &[]);
    send(&mut game, WARRIOR, 8);
    game.save(&save).unwrap();
    for (field, value, reason) in [
        (
            "standing",
            json!({"9":"sleep"}),
            "standing order for unit 9",
        ),
        (
            "standing",
            json!({"1":"explore"}),
            "standing order for unit 1",
        ),
        (
            "instructions",
            json!([{"after_orders":99,"instruction":{"unit":2,"order":"sleep"}}]),
            "instructions",
        ),
    ] {
        let changed = edited(&save, field, value);
        let problem = game.restore(&changed, RULES).unwrap_err();
        assert!(problem.contains(reason), "{problem}");
        assert_eq!(game.standing()[&WARRIOR], Standing::GoTo(at(8)));
    }
}

fn edited(save: &Path, field: &str, value: Value) -> PathBuf {
    let mut data: Value = serde_json::from_slice(&fs::read(save).unwrap()).unwrap();
    data["payload"][field] = value;
    data["checksum"] = json!(sim::fingerprint(&data["payload"]));
    let changed = save.with_extension("changed");
    fs::write(&changed, data.to_string()).unwrap();
    changed
}

#[test]
fn replay_names_a_standing_order_that_its_instructions_do_not_lead_to() {
    let save = file("disagrees");
    let mut game = with_warrior(1, json!([]), &[]);
    send(&mut game, WARRIOR, 9);
    next_turn(&mut game);
    game.save(&save).unwrap();
    for (field, value, part) in [
        ("standing", json!({"2":{"go_to":at(1)}}), "standing.2.go_to"),
        ("detours", json!({"2":[at(8)]}), "detours.2"),
        ("instructions", json!([]), "order 1"),
    ] {
        let changed = Session::load(&edited(&save, field, value), RULES).unwrap();
        let problem = changed.replay(RULES).unwrap_err();
        assert!(problem.contains(part), "{problem} should name {part}");
    }
    game.replay(RULES).unwrap();
}

const SCOUT: UnitId = SECOND;
const NOTHING_LEFT: Refusal = Refusal::NothingLeftToSee(UnitKind::Scout);

fn with_scout(rows: u16, tiles: Value, start: u16, others: &[Value]) -> Session {
    let mut units = vec![unit(HUMAN, SCOUT, "scout", at(start))];
    units.extend_from_slice(others);
    open(plains(rows, tiles, &units))
}

fn wild_land(seed: u64, computer: bool) -> Value {
    let camps = [Hex { column: 4, row: 7 }, Hex { column: 19, row: 7 }];
    let hexes = (0..24).flat_map(|column| (0..14).map(move |row| Hex { column, row }));
    let tiles = hexes.filter_map(|hex| {
        let terrain = match sim::fingerprint(&(seed, hex)) % 12 {
            0 | 1 => "mountain",
            2 | 3 => "hill",
            4 | 5 => "woodland",
            6 => "coast",
            _ => return None,
        };
        let open = camps.iter().all(|camp| camp.distance(hex) > 1);
        open.then(|| json!({"at":hex,"terrain":terrain}))
    });
    let scout = |camp: Hex| Hex {
        column: camp.column + 1,
        ..camp
    };
    let [home, abroad] = camps;
    json!({
        "map":{"columns":24,"rows":14,"tiles":tiles.collect::<Vec<_>>()},
        "city_center":{"food":3,"production":2,"science":1}, "buildings":[],
        "settler":{"id":SETTLER,"at":home},
        "rivals":[{"actor":RIVAL,"computer":computer}],
        "units":[
            unit(HUMAN, WARRIOR, "warrior", home),
            unit(HUMAN, SCOUT, "scout", scout(home)),
            unit(RIVAL, SETTLER, "settler", abroad),
            unit(RIVAL, WARRIOR, "warrior", abroad),
            unit(RIVAL, SCOUT, "scout", scout(abroad))
        ]
    })
}

fn explore_as_a_rival_would(game: &mut Session) -> Vec<UnitId> {
    let mut sent = Vec::new();
    let mut world = game.world().clone();
    let mut memory = Memory::default();
    let mut turn = Turn::new(&mut memory);
    loop {
        let decision = turn.next(&world.observe(), world.rulebook());
        world.apply(&decision.order).unwrap();
        match decision.goal {
            Goal::Research => {}
            Goal::Explore => {
                game.play(HUMAN, &decision.order).unwrap();
                let Order::Move { unit, .. } = decision.order else {
                    panic!("{decision:?}")
                };
                sent.push(unit);
            }
            _ => return sent,
        }
    }
}

fn rounds_explored_as_a_rival_would(world: &Value) -> u32 {
    let [mut alone, mut by_hand] = [(); 2].map(|()| open(world.clone()));
    let found = Order::FoundCity { settler: SETTLER };
    for game in [&mut alone, &mut by_hand] {
        game.play(HUMAN, &found).unwrap();
    }
    for unit in [WARRIOR, SCOUT] {
        instruct(&mut alone, unit, Some(Standing::Explore));
    }
    for round in 1..=60 {
        let sent = explore_as_a_rival_would(&mut by_hand);
        let [map, expected] = [&alone, &by_hand].map(|game| game.world().map());
        let in_sight = |hex: &Hex| map.contacts.iter().any(|other| other.at == *hex);
        let one_stepped_aside = !sent.is_sorted();
        let remembers_a_rival = !alone.detours().values().flatten().all(in_sight);
        if one_stepped_aside || remembers_a_rival {
            return round - 1;
        }
        assert!(map == expected, "round {round}: {:?}", map.units);
        if alone.standing().len() < 2 {
            return round;
        }
        for game in [&mut alone, &mut by_hand] {
            game.play(HUMAN, &Order::EndTurn).unwrap();
        }
    }
    60
}

#[test]
fn exploring_units_go_where_a_rival_would_send_them() {
    let mut compared = [0, 0];
    for seed in 0..20 {
        let contested = wild_land(seed, true);
        let mut empty = contested.clone();
        empty["rivals"] = json!([]);
        let units = empty["units"].as_array_mut().unwrap();
        units.retain(|unit| unit["owner"] == json!(HUMAN));
        for (rounds, world) in compared.iter_mut().zip([empty, contested]) {
            *rounds += rounds_explored_as_a_rival_would(&world);
        }
    }
    assert!(compared[0] > 600 && compared[1] > 100, "{compared:?}");
}

#[test]
fn a_scout_asks_for_orders_once_nothing_in_reach_is_left_to_see() {
    let mut game = with_scout(1, json!([]), 0, &[]);
    let mut halted = instruct(&mut game, SCOUT, Some(Standing::Explore)).halted;
    assert_eq!(column(&game, SCOUT), 4);
    assert!(!is_waiting(&game, SCOUT));
    while halted.is_empty() {
        halted = next_turn(&mut game).halted;
        assert!(game.world().round() < 6, "still exploring");
    }
    assert_eq!(halted, stopped(SCOUT, NOTHING_LEFT));
    assert_eq!(game.world().map().tiles.len(), 12, "all of it was seen");
    assert!(game.standing().is_empty());
    assert!(is_waiting(&game, SCOUT));

    let explore = Instruction {
        unit: SCOUT,
        order: Some(Standing::Explore),
    };
    instruct(&mut game, SCOUT, Some(Standing::Sleep));
    assert_eq!(game.instruct(explore).unwrap_err(), NOTHING_LEFT);
    assert_eq!(game.standing()[&SCOUT], Standing::Sleep);
}

#[test]
fn only_scouts_explore_everywhere_and_warriors_only_near_a_city() {
    let mut game = with_warrior(1, json!([]), &[]);
    let explore = |unit| Instruction {
        unit,
        order: Some(Standing::Explore),
    };
    let refused = game.instruct(explore(SETTLER)).unwrap_err();
    assert_eq!(refused, Refusal::CannotExplore);
    let nothing = Refusal::NothingLeftToSee(UnitKind::Warrior);
    assert_eq!(game.instruct(explore(WARRIOR)).unwrap_err(), nothing);
    let found = Order::FoundCity { settler: SETTLER };
    game.play(HUMAN, &found).unwrap();
    game.instruct(explore(WARRIOR)).unwrap();
    let mut halted = Vec::new();
    while halted.is_empty() {
        halted = next_turn(&mut game).halted;
        assert!(game.world().round() < 6, "still exploring");
    }
    assert_eq!(halted, stopped(WARRIOR, nothing));
    assert_eq!(column(&game, WARRIOR), 6);
}

#[test]
fn an_exploring_scout_looks_elsewhere_instead_of_waiting_for_a_rival_to_move() {
    let save = file("explore");
    let mut game = with_scout(1, json!([]), 5, &[rival_warrior(8)]);
    let mut halted = instruct(&mut game, SCOUT, Some(Standing::Explore)).halted;
    while halted.is_empty() {
        game.save(&save).unwrap();
        game.restore(&save, RULES).unwrap();
        halted = next_turn(&mut game).halted;
        assert!(
            game.world().round() < 8,
            "to and fro at {}",
            find(&game, SCOUT).at
        );
    }
    assert_eq!(halted, stopped(SCOUT, NOTHING_LEFT));
    let seen: Vec<_> = game.world().map().tiles.keys().copied().collect();
    assert_eq!(seen, (0..=9).map(at).collect::<Vec<_>>());
    assert_eq!(game.replay(RULES).unwrap(), game.world().observe());
}

#[test]
fn an_exploring_scout_waits_for_a_unit_that_moves_but_not_for_one_that_stays() {
    let ahead = unit(HUMAN, WARRIOR, "warrior", at(1));
    let mut game = with_scout(1, json!([]), 0, std::slice::from_ref(&ahead));
    instruct(&mut game, SCOUT, Some(Standing::Explore));
    assert_eq!(column(&game, SCOUT), 0, "the way is closed for now");
    send(&mut game, WARRIOR, 10);
    assert_eq!(next_turn(&mut game).halted, []);
    assert_eq!(column(&game, WARRIOR), 7);
    assert_eq!(column(&game, SCOUT), 4);

    let mut game = with_scout(1, json!([]), 0, &[ahead]);
    instruct(&mut game, SCOUT, Some(Standing::Explore));
    instruct(&mut game, WARRIOR, Some(Standing::Sleep));
    let turn = next_turn(&mut game);
    assert_eq!(turn.halted, stopped(SCOUT, Refusal::Occupied(at(1))));
    assert_eq!(game.standing()[&WARRIOR], Standing::Sleep);
}

fn scouting_reports(world: Value) -> Vec<(Vec<Event>, Observation)> {
    let mut game = open(world);
    let mut turn = instruct(&mut game, SCOUT, Some(Standing::Explore));
    let mut reports = Vec::new();
    while reports.len() < 5 {
        turn.events
            .retain(|event| matches!(event, Event::Moved { .. }));
        reports.push((turn.events, game.world().observe()));
        turn = next_turn(&mut game);
    }
    reports
}

#[test]
fn what_is_out_of_sight_never_changes_where_a_scout_looks() {
    for seed in 0..20 {
        let world = wild_land(seed, false);
        let reports = scouting_reports(world.clone());
        let seen = &reports.last().unwrap().1.map.tiles;
        let hexes = (0..24).flat_map(|column| (0..14).map(move |row| Hex { column, row }));
        let unseen: Vec<_> = hexes.filter(|hex| !seen.contains_key(hex)).collect();
        assert!(unseen.len() > 100, "seed {seed}");

        let mut changed = world;
        let tiles = changed["map"]["tiles"].as_array_mut().unwrap();
        tiles.retain(|tile| seen.keys().any(|hex| tile["at"] == json!(hex)));
        let (army, ridge) = unseen.split_at(20);
        tiles.extend(
            ridge
                .iter()
                .map(|hex| json!({"at":hex,"terrain":"mountain"})),
        );
        let units = changed["units"].as_array_mut().unwrap();
        units.retain(|unit| unit["owner"] == json!(HUMAN));
        let soldiers = (1..).zip(army);
        units.extend(soldiers.map(|(id, &hex)| unit(RIVAL, UnitId(id), "warrior", hex)));
        assert!(scouting_reports(changed) == reports, "seed {seed}");
    }
}

#[test]
fn a_script_can_let_a_scout_explore() {
    let units = [unit(HUMAN, SCOUT, "scout", at(0))];
    let script = file("explore-script");
    let steps = json!([
        {"standing":{"unit":SCOUT,"order":"explore"}},
        "standing_orders",
        {"standing":{"unit":SETTLER,"order":"explore"}}
    ]);
    let scenario = json!({"world": plains(1, json!([]), &units), "steps": steps});
    fs::write(&script, scenario.to_string()).unwrap();
    let played = lab(&["run"], &[&script]).unwrap();
    let orders = &played[1]["outcome"]["standing_orders"];
    assert_eq!(*orders, json!({"3":"explore"}));
    assert_eq!(
        played[2]["outcome"]["refused"],
        "only scouts and warriors explore"
    );
}
