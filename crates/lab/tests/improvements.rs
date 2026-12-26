#[allow(dead_code)]
mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::{RULES, RULES_FILE, assert_rejected, lab_with, printed, refusal};
use rivals::{Decision, Goal};
use serde_json::{Value, json};
use session::Session;
use sim::{ActorId, Order};

const HILL: (u16, u16) = (2, 1);
const SHIPPED_RULES: &str = include_str!("../../../content/rules.json");

fn path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("improvements-{name}.json"))
}

fn written(name: &str, data: &Value) -> PathBuf {
    let file = path(name);
    fs::write(&file, data.to_string()).unwrap();
    file
}

fn lab(rules: &Path, command: &str, file: &Path) -> Command {
    let mut lab = lab_with(rules);
    lab.arg(command).arg(file);
    lab
}

fn hex((column, row): (u16, u16)) -> Value {
    json!({"column": column, "row": row})
}

fn terrace(yields: &Value) -> Value {
    let effects = yields.as_object().unwrap().iter();
    let effects = effects
        .map(|(resource, amount)| json!({"kind": {"yield": resource}, "amount": {"flat": amount}}));
    json!({
        "source": {"improvement": {"terrain": "hill", "rounds": 3}},
        "effects": effects.collect::<Vec<_>>()
    })
}

fn rules_with(terrace: Value, cost: u32) -> Value {
    let mut rules: Value = serde_json::from_str(RULES).unwrap();
    rules["entries"]["terrace"] = terrace;
    rules["entries"]["terracing"] = json!({
        "source": {"technology": {"era": "ancient", "cost": cost, "prerequisites": []}},
        "effects": [{"kind": {"unlock": "terrace"}, "amount": {"flat": 1}}]
    });
    rules
}

fn terraces() -> Value {
    let mut rules = rules_with(terrace(&json!({"food": 3, "culture": 1})), 10);
    let effects = &mut rules["entries"]["terracing"]["effects"];
    effects.as_array_mut().unwrap().push(json!({
        "kind": {"yield": "gold"}, "amount": {"flat": 2},
        "per": {"worked_improvement": "terrace"}
    }));
    rules
}

fn build(improvement: &str) -> Value {
    json!({"order": {"improve": {"worker": 2, "improvement": improvement}}})
}

fn hillside(rounds: usize) -> Value {
    let mut steps = vec![
        json!({"order": {"found_city": {"settler": 1}}}),
        build("terrace"),
    ];
    steps.extend(vec![json!({"order": "end_turn"}); rounds]);
    steps.push(json!("observe"));
    json!({
        "world": {
            "map": {"columns": 6, "rows": 3, "tiles": [
                {"at": hex(HILL), "terrain": "hill", "yields": {"production": 1}},
                {"at": hex((0, 1)), "terrain": "hill", "yields": {"production": 3},
                    "improvement": "mine"}
            ]},
            "city_center": {"food": 14, "production": 1},
            "buildings": [],
            "sources": ["stone_cutting", "metal_casting", "terracing"],
            "settler": {"id": 1, "at": hex((1, 1))},
            "units": [{"owner": 1, "id": 2, "kind": "worker", "at": hex(HILL)}]
        },
        "steps": steps
    })
}

fn position(save: &Path) -> Value {
    let save: Value = serde_json::from_slice(&fs::read(save).unwrap()).unwrap();
    save["payload"]["position"].clone()
}

fn edit(save: &Path, change: impl FnOnce(&mut Value)) {
    let mut data: Value = serde_json::from_slice(&fs::read(save).unwrap()).unwrap();
    change(&mut data["payload"]);
    data["checksum"] = json!(sim::fingerprint(&data["payload"]));
    fs::write(save, data.to_string()).unwrap();
}

fn seen_tile(observed: &Value, at: (u16, u16)) -> Value {
    let mut tiles = observed["map"]["tiles"].as_array().unwrap().iter();
    let tile = tiles.find(|seen| seen["tile"]["at"] == hex(at));
    tile.unwrap()["tile"].clone()
}

#[test]
fn a_worker_finishes_an_added_improvement_across_a_save_and_only_it_counts_for_its_effect() {
    let rules = written("rules", &terraces());
    let scenario = written("hillside", &hillside(5));
    let [half, done] = ["half", "done"].map(path);
    let run = |arguments: &[&str], save: &Path| {
        let mut run = lab(&rules, "run", &scenario);
        printed(
            run.arg("--save")
                .arg(save)
                .args(arguments)
                .output()
                .unwrap(),
        )
    };
    let full = run(&[], &done);
    let played = run(&["--at-round", "3"], &half).as_array().unwrap().len();

    let paused = position(&half);
    assert_eq!(
        paused["actors"][0]["empire"]["civilians"]["projects"]["2"],
        json!({"worker": 2, "at": hex(HILL), "improvement": "terrace", "remaining": 1})
    );
    assert_eq!(paused["improvements"], json!([]));
    let built = json!([{"at": hex(HILL), "improvement": "terrace"}]);
    assert_eq!(position(&done)["improvements"], built);

    let resume = |file: Option<&Path>| {
        let mut resume = lab(&rules, "resume", &half);
        printed(resume.args(file).output().unwrap())
    };
    let tail = resume(Some(&scenario));
    let full = full.as_array().unwrap();
    assert_eq!(tail.as_array().unwrap()[..], full[played..]);
    assert_eq!(
        full[4]["outcome"]["accepted"][1]["settled"]["improved"],
        built
    );
    let replay = lab(&rules, "replay", &done).output().unwrap();
    let end = &full.last().unwrap()["outcome"]["observed"];
    assert_eq!(&printed(replay), end);
    assert_rejected(
        "content",
        lab(Path::new(RULES_FILE), "resume", &half)
            .output()
            .unwrap(),
    );

    assert_eq!(
        seen_tile(end, HILL),
        json!({
            "at": hex(HILL), "terrain": "hill", "improvement": "terrace",
            "yields": {"food": 3, "production": 1, "gold": 0, "science": 0, "culture": 1}
        })
    );
    let sources = end["cities"][0]["sources"].as_array().unwrap();
    for line in [
        json!({"source": "metal_casting", "resource": "production", "amount": {"flat": 1}}),
        json!({"source": "terracing", "resource": "gold", "amount": {"flat": 2}}),
        json!({"source": "worked_tiles", "resource": "food", "amount": {"flat": 17}}),
        json!({"source": "worked_tiles", "resource": "production", "amount": {"flat": 5}}),
        json!({"source": "worked_tiles", "resource": "culture", "amount": {"flat": 1}}),
    ] {
        assert!(sources.contains(&line), "{line} is not in {sources:?}");
    }

    let game = Session::load(&done, &terraces().to_string()).unwrap();
    let notices = json!(game.notices());
    let finished = json!({"round": 4, "at": hex(HILL), "kind": {"improved": "terrace"}});
    assert!(notices.as_array().unwrap().contains(&finished));
}

#[test]
fn finishing_work_keeps_what_changed_on_the_hex_in_the_meantime() {
    let rules = written("kept-rules", &terraces());
    let scenario = written("kept", &hillside(2));
    let save = path("kept-save");
    let mut run = lab(&rules, "run", &scenario);
    printed(run.arg("--save").arg(&save).output().unwrap());
    edit(&save, |payload| {
        payload["initial"]["map"]["tiles"][0]["yields"] = json!({"production": 1, "gold": 4});
    });
    let mut game = Session::load(&save, &terraces().to_string()).unwrap();
    for _ in 0..2 {
        game.play(ActorId(1), &Order::EndTurn).unwrap();
    }
    game.save(&save).unwrap();
    let game = Session::load(&save, &terraces().to_string()).unwrap();
    let tile = seen_tile(&json!(game.world().observe()), HILL);
    assert_eq!(tile["improvement"], "terrace");
    assert_eq!(
        tile["yields"],
        json!({"food": 3, "production": 1, "gold": 4, "science": 0, "culture": 1})
    );
}

#[test]
fn a_save_with_impossible_work_is_refused() {
    let rules = terraces().to_string();
    let file = written("damaged-rules", &terraces());
    let scenario = written("damaged", &hillside(4));
    let good = path("damaged-good");
    let mut run = lab(&file, "run", &scenario);
    printed(
        run.arg("--save")
            .arg(&good)
            .args(["--at-round", "3"])
            .output()
            .unwrap(),
    );
    let project = "/position/actors/0/empire/civilians/projects/2/improvement";
    let remembered = "/position/actors/0/exploration/view/tiles/0/tile/improvement";
    for (field, value, problem) in [
        (project, json!("terrase"), "worker 2"),
        (project, json!("farm"), "worker 2"),
        (
            "/position/improvements",
            json!([{"at": hex(HILL), "improvement": "terrase"}]),
            "column 2, row 1",
        ),
        (
            "/position/improvements",
            json!([{"at": hex((9, 9)), "improvement": "terrace"}]),
            "column 9, row 9",
        ),
        (
            "/position/improvements",
            json!([{"at": hex(HILL), "improvement": "mine"}]),
            "worker 2",
        ),
        (
            "/position/improvements",
            json!([{"at": hex((0, 1)), "improvement": "terrace"}]),
            "column 0, row 1",
        ),
        (remembered, json!("terrase"), "saved memory of"),
        (
            "/position/actors/0/exploration/view/units",
            json!([
                {"id": 2, "kind": "worker", "at": hex(HILL), "movement": 0},
                {"id": 1, "kind": "worker", "at": hex(HILL), "movement": 3}
            ]),
            "unit 1: column 2, row 1 is occupied",
        ),
    ] {
        let bad = path("damaged-bad");
        fs::copy(&good, &bad).unwrap();
        edit(&bad, |payload| {
            *payload.pointer_mut(field).unwrap() = value.clone()
        });
        let error = Session::load(&bad, &rules).err().unwrap();
        assert!(error.contains(problem), "{field} {value}: {error}");
    }
}

#[test]
fn a_bad_improvement_or_reference_fails_on_load_and_names_the_field() {
    let scenario = written("bad-content", &hillside(1));
    let source = "/entries/terrace/source/improvement";
    let counted = "/entries/terracing/effects/1/per/worked_improvement";
    for (pointer, value, field) in [
        (
            format!("{source}/terrain"),
            json!("swamp"),
            "entries.terrace.source.improvement.terrain",
        ),
        (
            format!("{source}/terrain"),
            json!("mountain"),
            "entries.terrace.source.improvement.terrain",
        ),
        (
            format!("{source}/rounds"),
            json!(0),
            "entries.terrace.source.improvement.rounds",
        ),
        (
            "/entries/terrace/effects".into(),
            json!([]),
            "entries.terrace.effects",
        ),
        (
            counted.into(),
            json!("terrase"),
            "entries.terracing.effects[1].per.worked_improvement",
        ),
        (
            counted.into(),
            json!("workshop"),
            "entries.terracing.effects[1].per.worked_improvement",
        ),
        (
            "/entries/terracing/effects/0/kind/unlock".into(),
            json!("terrase"),
            "entries.terracing.effects[0].kind.unlock",
        ),
        (
            "/entries/terracing/effects/0/kind/unlock".into(),
            json!("workshop"),
            "entries.terracing.effects[0].kind.unlock",
        ),
    ] {
        let mut rules = terraces();
        *rules.pointer_mut(&pointer).unwrap() = value;
        let rules = written("bad-rules", &rules);
        let output = lab(&rules, "run", &scenario).output().unwrap();
        assert_rejected(field, output);
    }

    let mut locked = terraces();
    locked["entries"]
        .as_object_mut()
        .unwrap()
        .remove("terracing");
    let output = lab(&written("locked-rules", &locked), "run", &scenario).output();
    assert_rejected(
        "entries.terrace: missing technology unlock",
        output.unwrap(),
    );

    let rules = written("good-rules", &terraces());
    let mut unknown = hillside(0);
    unknown["world"]["map"]["tiles"][1]["improvement"] = json!("terrase");
    let output = lab(&rules, "run", &written("bad-tile", &unknown)).output();
    assert_rejected("world.map.tiles[1].improvement", output.unwrap());

    let mut order = hillside(0);
    order["steps"][1] = build("terrase");
    let run = lab(&rules, "run", &written("bad-order", &order)).output();
    assert!(refusal(&printed(run.unwrap())[1]).contains("terrase"));
}

#[test]
fn the_rules_option_names_a_file_it_cannot_read_and_needs_a_value() {
    let scenario = written("option", &hillside(0));
    let output = lab(Path::new("no-such-rules.json"), "run", &scenario).output();
    assert_rejected("no-such-rules.json", output.unwrap());
    let bare = lab(&written("spare", &terraces()), "run", &scenario)
        .arg("--rules")
        .output()
        .unwrap();
    assert_eq!(bare.status.code(), Some(2));
    assert!(String::from_utf8(bare.stderr).unwrap().contains("--rules"));
}

#[test]
fn without_the_option_the_opening_plays_under_the_shipped_rules() {
    let opening = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scenarios/rival.json");
    let mut lab = Command::new(env!("CARGO_BIN_EXE_lab"));
    let save = path("shipped-save");
    let run = lab.args(["run", opening, "--save"]).arg(&save).output();
    printed(run.unwrap());
    assert!(Session::load(&save, SHIPPED_RULES).is_ok());
    let mut lab = Command::new(env!("CARGO_BIN_EXE_lab"));
    let turns = printed(lab.args(["trace", opening]).output().unwrap());
    let turns = turns.as_array().unwrap();
    assert!(!turns.is_empty());
    assert!(turns.iter().all(|turn| turn["cut_short"].is_null()));
}

fn rival_on_hills(known: &[&str]) -> Value {
    let tiles = (0..12 * 7).map(|index| {
        let at = (index % 12, index / 12);
        let rich = [(3, 2), (4, 3)].contains(&at);
        let production = if rich { 4 } else { 1 };
        json!({
            "at": hex(at), "terrain": "hill",
            "yields": {"food": 1, "production": production}
        })
    });
    json!({
        "map": {"columns": 12, "rows": 7, "tiles": tiles.collect::<Vec<_>>()},
        "city_center": {"food": 3, "production": 4, "gold": 1, "science": 4, "culture": 1},
        "buildings": [],
        "settler": {"id": 1, "at": hex((11, 6))},
        "rivals": [{"actor": 2, "computer": true, "sources": known}],
        "units": [
            {"owner": 2, "id": 1, "kind": "settler", "at": hex((3, 3))},
            {"owner": 2, "id": 2, "kind": "worker", "at": hex((3, 4))}
        ]
    })
}

fn decisions(world: Value, rules: &Value, rounds: u32) -> Vec<Decision> {
    let world = serde_json::from_value(world).unwrap();
    let mut game = Session::new(world, &rules.to_string()).unwrap();
    game.start_trace();
    while game.world().round() <= rounds {
        game.play(ActorId(1), &Order::EndTurn).unwrap();
    }
    let turns = game.take_trace();
    assert!(turns.iter().all(|turn| turn.cut_short.is_none()));
    turns.into_iter().flat_map(|turn| turn.decisions).collect()
}

fn improvements_begun(decisions: &[Decision]) -> Vec<&str> {
    let orders = decisions.iter().map(|decision| &decision.order);
    let begun = orders.filter_map(|order| match order {
        Order::Improve { improvement, .. } => Some(improvement.id()),
        _ => None,
    });
    begun.collect()
}

fn first_research(decisions: &[Decision]) -> &Decision {
    let mut research = decisions.iter().filter(|d| d.goal == Goal::Research);
    research.next().unwrap()
}

#[test]
fn a_rival_researches_and_builds_an_added_improvement_when_its_land_makes_it_worthwhile() {
    let world = || rival_on_hills(&["stone_cutting"]);
    let usual: Value = serde_json::from_str(RULES).unwrap();
    let before = decisions(world(), &usual, 20);
    assert!(improvements_begun(&before).iter().all(|id| *id == "mine"));

    let after = decisions(world(), &terraces(), 20);
    let Order::SetResearch { queue } = &first_research(&after).order else {
        panic!("no research order")
    };
    assert_eq!(queue, &["terracing"]);
    assert!(improvements_begun(&after).contains(&"terrace"));
}

#[test]
fn a_rival_does_not_pay_for_a_worse_way_to_improve_the_same_land() {
    let worse = rules_with(terrace(&json!({"production": 1})), 1);
    let seen = decisions(rival_on_hills(&["stone_cutting"]), &worse, 4);
    let options = &first_research(&seen).options;
    assert!(options.iter().all(|choice| choice.option != "terracing"));
}

#[test]
fn a_rival_values_land_once_when_one_goal_unlocks_two_ways_to_improve_it() {
    let one = rules_with(terrace(&json!({"production": 3})), 10);
    let mut together = one.clone();
    together["entries"]["vineyard"] = one["entries"]["terrace"].clone();
    let unlock = json!({"kind": {"unlock": "vineyard"}, "amount": {"flat": 1}});
    let mut in_turn = together.clone();
    let effects = &mut together["entries"]["terracing"]["effects"];
    effects.as_array_mut().unwrap().push(unlock.clone());
    in_turn["entries"]["viticulture"] = json!({
        "source": {"technology": {"era": "ancient", "cost": 10, "prerequisites": ["terracing"]}},
        "effects": [unlock]
    });
    let unlocks = |rules: &Value, goal: &str| {
        let seen = decisions(rival_on_hills(&["stone_cutting"]), rules, 2);
        let options = &first_research(&seen).options;
        let choice = options.iter().find(|choice| choice.option == goal);
        choice.unwrap().factors["unlocks"]
    };
    let expected = unlocks(&one, "terracing");
    assert!(expected > 0);
    assert_eq!(unlocks(&together, "terracing"), expected);
    assert_eq!(unlocks(&in_turn, "viticulture"), expected);
}

#[test]
fn a_second_way_to_improve_a_hex_does_not_promise_a_worker_a_second_job() {
    let known = ["stone_cutting", "terracing"];
    let twin = rules_with(terrace(&json!({"production": 2})), 10);
    let mut single = twin.clone();
    let entries = single["entries"].as_object_mut().unwrap();
    entries["terrace"]["source"]["improvement"]["terrain"] = json!("woodland");
    let worker = |rules: &Value| {
        let mut world = rival_on_hills(&known);
        world["units"].as_array_mut().unwrap().pop();
        let seen = decisions(world, rules, 2);
        let mut produce = seen.into_iter().filter(|d| d.goal == Goal::Produce);
        let options = produce.next().unwrap().options;
        let worker = options.into_iter().find(|choice| choice.option == "worker");
        worker.unwrap().factors["gain"]
    };
    assert_eq!(worker(&twin), worker(&single));
}
