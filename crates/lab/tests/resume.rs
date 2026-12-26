use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{Value, json};
use session::{Input, News, Session};
use sim::{ActorId, CityId, Order, UnitId};

const CONTENT: &str = include_str!("../../../content/rules.json");
const LAB: &str = env!("CARGO_BIN_EXE_lab");

fn path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("resume-{name}.json"))
}

fn expand() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/expand.json")
}

fn script(name: &str, data: Value) -> PathBuf {
    let file = path(name);
    fs::write(&file, data.to_string()).unwrap();
    file
}

fn lab(command: &str, file: &Path) -> Command {
    let mut cmd = Command::new(LAB);
    cmd.arg(command).arg(file);
    cmd
}

fn output(cmd: &mut Command) -> Value {
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn failure(out: Output) -> String {
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    String::from_utf8(out.stderr).unwrap()
}

#[test]
fn loading_at_round_thirty_matches_every_remaining_step_and_replays_from_the_start() {
    let save = path("opening");
    let full = output(&mut lab("run", &expand()));
    let prefix = output(
        lab("run", &expand())
            .arg("--save")
            .arg(&save)
            .args(["--at-round", "30"]),
    );
    let n = prefix.as_array().unwrap().len();
    assert_eq!(
        prefix[n - 1]["outcome"]["accepted"][1]["settled"]["round"],
        30
    );
    assert_eq!(output(&mut lab("resume", &save))["round"], 30);
    let tail = output(lab("resume", &save).arg(expand()));
    assert_eq!(
        tail.as_array().unwrap().as_slice(),
        &full.as_array().unwrap()[n..]
    );
    let last = &tail.as_array().unwrap().last().unwrap()["outcome"]["observed"];
    assert_eq!(last["round"], 60);
    assert_eq!(last["cities"][2]["at"]["column"], 9);
    let replay = output(&mut lab("replay", &save));
    assert_eq!(replay, output(&mut lab("resume", &save)));
}

#[test]
fn replay_names_the_first_changed_order_even_if_the_queue_would_be_identical() {
    let save = path("original");
    output(lab("run", &expand()).arg("--save").arg(&save));
    let mut changed: Value =
        serde_json::from_str(include_str!("../../../scenarios/expand.json")).unwrap();
    changed["steps"][1]["order"]["set_research"]["queue"]
        .as_array_mut()
        .unwrap()
        .push(json!("surveying"));
    changed["steps"][2]["order"] = json!("end_turn");
    let other = script("changed", changed);
    let error = failure(lab("replay", &save).arg(other).output().unwrap());
    for detail in ["order 2", "round 1", "actor 1", "set_research.queue[3]"] {
        assert!(error.contains(detail), "{error}");
    }
}

fn at(column: u16) -> Value {
    json!({"column":column,"row":0})
}

fn found() -> Value {
    json!({"order":{"found_city":{"settler":1}}})
}

fn end() -> Value {
    json!({"order":"end_turn"})
}

fn moved(unit: u32, columns: &[u16]) -> Value {
    let path: Vec<_> = columns.iter().copied().map(at).collect();
    json!({"order":{"move":{"unit":unit,"path":path}}})
}

fn opening() -> Value {
    json!({
        "seed":42, "map":{"columns":11,"rows":1,"tiles":[]},
        "city_center":{"food":2,"gold":20,"science":6,"culture":8,"production":18},
        "buildings":[{"id":"workshop","cost":18}],
        "actor":7,"settler":{"id":1,"at":at(0)},
        "rivals":[{"actor":3}],
        "units":[{"owner":3,"id":1,"kind":"settler","at":at(4)}]
    })
}

fn observed(step: &Value) -> &Value {
    &step["outcome"]["observed"]
}

#[test]
fn seats_compete_for_one_border_but_settle_their_own_accounts_and_grants() {
    let build = json!({"order":{"set_production":{"city":1,"queue":["workshop"]}}});
    let buy = json!({"order":{"buy_tile":{"city":1,"tile":at(2)}}});
    let steps = json!([
        found(),
        build,
        end(),
        "observe",
        found(),
        build,
        end(),
        "observe",
        end(),
        buy,
        "observe",
        end(),
        "observe"
    ]);
    let file = script("border", json!({"world":opening(),"steps":steps}));
    let save = path("seats");
    let first = output(
        lab("run", &file)
            .arg("--save")
            .arg(&save)
            .args(["--at-round", "2"]),
    );
    assert_eq!(observed(&first[3])["round"], 1);
    assert_eq!(observed(&first[3])["map"]["actor"], 3);
    let second = output(lab("resume", &save).arg(file));
    let a = observed(&second[0]);
    let b = observed(&second[3]);
    assert_eq!(a["map"]["actor"], 7);
    assert_eq!(a["cities"][0]["territory"], json!([at(0), at(1), at(2)]));
    assert_eq!(
        b["cities"][0]["territory"],
        json!([at(3), at(4), at(5), at(6)])
    );
    assert!(
        second[2]["outcome"]["refused"]
            .as_str()
            .unwrap()
            .contains("border")
    );
    for actor in [a, b] {
        assert_eq!(actor["round"], 2);
        assert_eq!(actor["gold"], 20);
        assert_eq!(actor["workers"], 1);
        assert_eq!(actor["map"]["units"][0]["id"], 2);
    }
    assert_eq!(observed(&second[5])["round"], 3);
    assert_eq!(observed(&second[5])["gold"], 40);
}

#[test]
fn contact_survives_lost_sight_but_only_finished_discoveries_change_prices() {
    let mut world = opening();
    world["units"] = json!([
        {"owner":7,"id":2,"kind":"scout","at":at(0)},
        {"owner":3,"id":1,"kind":"settler","at":at(9)},
        {"owner":3,"id":2,"kind":"scout","at":at(6)}
    ]);
    world["rivals"][0]["sources"] = json!(["stone_cutting"]);
    let research = json!({"order":{"set_research":{"queue":["furrows"]}}});
    let steps = json!([
        research,
        "observe",
        moved(2, &[1, 2, 3, 4]),
        "observe",
        end(),
        found(),
        research,
        moved(2, &[7, 8, 9, 10]),
        end(),
        moved(2, &[3, 2, 1, 0]),
        "observe",
        end(),
        "observe",
        end(),
        "observe",
        end(),
        end(),
        "observe"
    ]);
    let file = script("contact", json!({"world":world,"steps":steps}));
    let save = path("contact-save");
    let first = output(
        lab("run", &file)
            .arg("--save")
            .arg(&save)
            .args(["--at-round", "2"]),
    );
    assert_eq!(observed(&first[1])["discoveries"], json!({}));
    assert_eq!(
        observed(&first[3])["discoveries"],
        json!({"3":["stone_cutting"]})
    );
    assert_eq!(observed(&first[3])["map"]["contacts"][0]["id"], 2);
    let rest = output(lab("resume", &save).arg(file));
    let human = observed(&rest[1]);
    let rival = observed(&rest[3]);
    assert_eq!(human["map"]["contacts"], json!([]));
    assert_eq!(
        human["map"]["tiles"].as_array().unwrap().last().unwrap()["tile"]["at"],
        at(6)
    );
    assert_eq!(rival["map"]["tiles"][0]["tile"]["at"], at(4));
    assert_eq!(rival["map"]["tiles"][0]["last_seen"], 1);
    assert_eq!(rival["research"]["progress"], json!({"furrows":6}));
    assert_eq!(observed(&rest[5])["research"]["cost"], 12);
    assert_eq!(observed(&rest[8])["research"]["cost"], 11.52);
    assert_eq!(
        observed(&rest[8])["discoveries"],
        json!({"3":["furrows","stone_cutting"]})
    );
}

#[test]
fn foreign_land_glimpsed_during_a_move_stays_on_the_map_after_it_leaves_sight() {
    let mut world = opening();
    world["units"] = json!([
        {"owner":7,"id":2,"kind":"scout","at":at(8)},
        {"owner":3,"id":1,"kind":"settler","at":at(4)}
    ]);
    let steps = json!([
        found(),
        end(),
        found(),
        end(),
        moved(2, &[7, 8, 9, 10]),
        "observe"
    ]);
    let file = script("glimpse", json!({"world":world,"steps":steps}));
    let save = path("glimpse-save");
    let run = output(lab("run", &file).arg("--save").arg(&save));
    let seen = observed(&run[5]);
    assert_eq!(seen["map"]["borders"], json!([[at(3), 3]]));
    let tile = |column: u16| {
        let tiles = seen["map"]["tiles"].as_array().unwrap().iter();
        let mut tiles = tiles.filter(|seen| seen["tile"]["at"] == at(column));
        tiles.next().unwrap()
    };
    assert_eq!(tile(5)["foreign_owner"], 3);
    assert_eq!(tile(5)["last_seen"], 2);
    assert!(tile(6).get("foreign_owner").is_none());
    assert_eq!(&output(&mut lab("resume", &save)), seen);
}

#[test]
fn busy_worker_pending_grant_and_research_survive_a_midturn_save() {
    let mut world = opening();
    world["map"] = json!({"columns":5,"rows":1,"tiles":[
        {"at":at(2),"terrain":"mountain"},{"at":at(3),"terrain":"mountain"}
    ]});
    world["sources"] = json!(["furrows"]);
    world["units"] = json!([
        {"owner":7,"id":2,"kind":"worker","at":at(1)},
        {"owner":7,"id":3,"kind":"settler","at":at(4)}
    ]);
    world["rivals"] = json!([]);
    let build = |city, item| json!({"order":{"set_production":{"city":city,"queue":[item]}}});
    let mut steps = json!([
        found(), build(1,"worker"), end(), build(1,"workshop"),
        {"order":{"set_research":{"queue":["stone_cutting"]}}},
        {"order":{"improve":{"worker":2,"improvement":"farm"}}}, end(),
        moved(2,&[0]), "observe"
    ]);
    let file = script("busy", json!({"world":world,"steps":steps}));
    let save = path("busy-save");
    let run = output(lab("run", &file).arg("--save").arg(&save));
    let before = output(&mut lab("resume", &save));
    assert_eq!(&before, observed(&run[8]));
    assert_eq!(before["pending"][0]["count"], 1);
    assert_eq!(before["projects"][0]["remaining"], 1);
    assert_eq!(before["research"]["progress"]["stone_cutting"], 6);
    steps.as_array_mut().unwrap().extend([
        json!({"order":{"found_city":{"settler":3}}}),
        build(2, "workshop"),
        end(),
        end(),
        json!("observe"),
    ]);
    let file = script("finish", json!({"world":world,"steps":steps}));
    let rest = output(lab("resume", &save).arg(file));
    let after = observed(rest.as_array().unwrap().last().unwrap());
    assert_eq!(after["workers"], 3);
    assert_eq!(after["map"]["units"][2]["id"], 5);
    assert_eq!(after["map"]["tiles"][1]["tile"]["improvement"], "farm");
    assert_eq!(after["pending"], json!([]));
    assert_eq!(after["research"]["overflow"], 1.5);
    assert_eq!(output(&mut lab("replay", &save)), before);
}

#[test]
fn failed_loads_leave_live_play_and_the_previous_good_file_untouched() {
    let mut game = Session::new(serde_json::from_value(opening()).unwrap(), CONTENT).unwrap();
    let good = path("good");
    game.save(&good).unwrap();
    let bytes = fs::read(&good).unwrap();
    game.play(ActorId(7), &Order::FoundCity { settler: UnitId(1) })
        .unwrap();
    let current = game.world().observe();
    let bad = path("damaged");
    fs::write(&bad, &bytes[..bytes.len() / 2]).unwrap();
    assert!(game.restore(&bad, CONTENT).is_err());
    for (field, invalid, problem) in [
        ("format_version", 5, "format"),
        ("rules_version", 999, "rules"),
        ("content_id", 999, "content"),
        ("checksum", 999, "checksum"),
    ] {
        let mut data: Value = serde_json::from_slice(&bytes).unwrap();
        data[field] = json!(invalid);
        fs::write(&bad, data.to_string()).unwrap();
        let err = game.restore(&bad, CONTENT).unwrap_err();
        assert!(err.contains(problem), "{err}");
        assert_eq!(game.world().observe(), current);
    }
    assert_eq!(fs::read(&good).unwrap(), bytes);
    assert!(game.play(ActorId(3), &Order::EndTurn).is_err());
    assert_eq!(game.world().observe(), current);
    game.play(ActorId(7), &Order::EndTurn).unwrap();
    assert!(game.save(&good).is_err());
    assert_eq!(fs::read(&good).unwrap(), bytes);
    assert_eq!(game.world().map().actor, ActorId(3));
}

#[test]
fn a_failed_autosave_does_not_turn_a_committed_settlement_into_a_refusal() {
    let mut world = opening();
    world["rivals"] = json!([]);
    world["units"] = json!([]);
    let mut game = Session::new(serde_json::from_value(world).unwrap(), CONTENT).unwrap();
    let dir = path(&format!("slot-{}", std::process::id()));
    let offline = dir.with_extension("offline");
    fs::create_dir(&dir).unwrap();
    game.enable_autosave(&dir.join("turn")).unwrap();
    fs::rename(&dir, &offline).unwrap();
    game.play(ActorId(7), &Order::FoundCity { settler: UnitId(1) })
        .unwrap();
    let committed = game.play(ActorId(7), &Order::EndTurn).unwrap();
    assert!(committed.autosave_error.is_some());
    let sim::Event::Settled(accounts) = &committed.events[1] else {
        panic!("missing settlement")
    };
    assert_eq!(accounts.gold.hundredths(), 2000);
    assert_eq!(game.world().round(), 2);
    assert_eq!(game.world().observe(), game.replay(CONTENT).unwrap());
    let old = Session::load(&offline.join("turn"), CONTENT).unwrap();
    assert_eq!(old.world().round(), 1);
    assert!(old.world().observe().cities.is_empty());
    fs::remove_file(offline.join("turn")).unwrap();
    fs::remove_dir(offline).unwrap();
}

#[test]
fn a_hidden_city_cannot_add_information_to_an_already_blocked_site() {
    let run = |column| {
        let mut world = opening();
        world["units"] = json!([
            {"owner":7,"id":2,"kind":"settler","at":at(3)},
            {"owner":3,"id":1,"kind":"settler","at":at(column)}
        ]);
        let file = script(
            &format!("spacing-{column}"),
            json!({
                "world":world, "steps":[found(),end(),found(),end(),"observe",{"order":{"found_city":{"settler":2}}}]
            }),
        );
        output(&mut lab("run", &file))
    };
    let near = run(6);
    let far = run(7);
    assert_eq!(observed(&near[4])["map"]["blocked_sites"], json!([at(3)]));
    assert_eq!(near[4], far[4]);
    assert_eq!(near[5], far[5]);
    assert!(
        near[5]["outcome"]["refused"]
            .as_str()
            .unwrap()
            .contains("four")
    );
}

fn changed_save(name: &str, source: &Path, change: impl FnOnce(&mut Value)) -> PathBuf {
    let mut data: Value = serde_json::from_slice(&fs::read(source).unwrap()).unwrap();
    change(&mut data["payload"]);
    data["checksum"] = json!(sim::fingerprint(&data["payload"]));
    script(name, data)
}

#[test]
fn replay_rejects_a_moved_notice_even_when_the_position_matches() {
    let game = Session::new(serde_json::from_value(opening()).unwrap(), CONTENT).unwrap();
    let save = path("notice");
    game.save(&save).unwrap();
    let changed = changed_save("moved-notice", &save, |payload| {
        payload["notices"][0]["at"] = at(1);
    });
    let error = failure(lab("replay", &changed).output().unwrap());
    assert!(error.contains("notices[0].at.column"), "{error}");
}

#[test]
fn training_a_settler_is_not_starvation_and_does_not_hide_real_growth() {
    for (food, expected) in [(26, None), (30, Some(5))] {
        let mut world = opening();
        world["city_center"] = json!({"food":food,"production":18});
        world["rivals"] = json!([]);
        world["units"] = json!([]);
        let mut game = Session::new(serde_json::from_value(world).unwrap(), CONTENT).unwrap();
        let mut play = |order| game.play(ActorId(7), &order).unwrap();
        play(Order::FoundCity { settler: UnitId(1) });
        for _ in 0..3 {
            play(Order::EndTurn);
        }
        play(Order::SetProduction {
            city: CityId(1),
            queue: vec!["settler".into()],
        });
        play(Order::EndTurn);
        play(Order::EndTurn);
        let mut growth = None;
        let mut trained = false;
        for notice in game.notices().iter().filter(|notice| notice.round == 6) {
            match &notice.kind {
                News::Grew { population, .. } => growth = Some(*population),
                News::Starved { .. } => panic!("training did not cost food"),
                News::Completed { product, .. } => trained = product == "settler",
                _ => {}
            }
        }
        assert!(trained);
        assert_eq!(growth, expected);
    }
}

#[test]
fn replay_detects_a_passive_sighting_on_the_move_that_caused_it() {
    let mut world = opening();
    world["settler"]["at"] = at(2);
    world["units"] = json!([
        {"owner":7,"id":2,"kind":"settler","at":at(3)},
        {"owner":3,"id":1,"kind":"scout","at":at(6)}
    ]);
    let file = script(
        "sighting",
        json!({"world":world,"steps":[found(),moved(2,&[4,3])]}),
    );
    let save = path("sighting-save");
    output(lab("run", &file).arg("--save").arg(&save));
    let changed = changed_save("missed", &save, |payload| {
        payload["history"][1]["order"]["move"]["path"][0] = at(2);
    });
    let error = failure(lab("replay", &changed).output().unwrap());
    assert!(
        error.contains("order 2") && error.contains("state.contacts"),
        "{error}"
    );
}

#[test]
fn inconsistent_grants_and_unknown_research_are_rejected_before_installing_a_save() {
    let mut game = Session::new(serde_json::from_value(opening()).unwrap(), CONTENT).unwrap();
    let current = game.world().observe();
    let file = script(
        "workshop",
        json!({"world":opening(),"steps":[
            found(), {"order":{"set_production":{"city":1,"queue":["workshop"]}}},end(),end()
        ]}),
    );
    let save = path("workshop-save");
    output(lab("run", &file).arg("--save").arg(&save));
    for (field, value, problem) in [
        ("/effects/grants_paid", json!([]), "grants_paid"),
        ("/research/queue", json!(["unknown"]), "unknown"),
    ] {
        let bad = changed_save("bad-state", &save, |payload| {
            *payload["position"]["actors"][0]["empire"]
                .pointer_mut(field)
                .unwrap() = value;
        });
        let error = game.restore(&bad, CONTENT).unwrap_err();
        assert!(error.contains(problem), "{error}");
        assert_eq!(game.world().observe(), current);
    }
}

#[test]
fn replay_names_where_a_saved_position_departs_from_its_own_orders() {
    let file = script(
        "honest",
        json!({"world":opening(),"steps":[found(),end(),end()]}),
    );
    let save = path("honest-save");
    output(lab("run", &file).arg("--save").arg(&save));
    output(&mut lab("replay", &save));
    let changed = changed_save("richer", &save, |payload| {
        payload["position"]["actors"][0]["empire"]["gold"] = json!(900);
    });
    let error = failure(lab("replay", &changed).output().unwrap());
    assert!(
        error.contains("saved position") && error.contains("actors[0].empire.gold"),
        "{error}"
    );
}

#[test]
fn a_temporary_file_left_by_a_crash_does_not_block_saving() {
    let game = Session::new(serde_json::from_value(opening()).unwrap(), CONTENT).unwrap();
    let save = path("after-crash");
    let mut leftover = save.clone().into_os_string();
    leftover.push(format!(".{}.tmp", std::process::id()));
    let leftover = PathBuf::from(leftover);
    fs::write(&leftover, "{").unwrap();
    game.save(&save).unwrap();
    assert!(!leftover.exists());
    assert_eq!(
        Session::load(&save, CONTENT).unwrap().world().observe(),
        game.world().observe()
    );
}

#[test]
fn wrong_actor_refusals_keep_their_order_number_and_replay_without_advancing() {
    let definition: sim::WorldDefinition = serde_json::from_value(opening()).unwrap();
    let mut game = Session::new(definition.clone(), CONTENT).unwrap();
    assert!(matches!(
        game.play(ActorId(3), &Order::EndTurn),
        Err(sim::Refusal::NotYourTurn)
    ));
    game.play(ActorId(7), &Order::FoundCity { settler: UnitId(1) })
        .unwrap();
    let save = path("wrong-actor");
    game.save(&save).unwrap();
    let loaded = Session::load(&save, CONTENT).unwrap();
    let error = loaded
        .check_script(
            &definition,
            [Input::Order(&Order::EndTurn); 2].into_iter(),
            true,
        )
        .unwrap_err();
    assert!(
        error.contains("order 2") && error.contains("found_city"),
        "{error}"
    );
    assert_eq!(loaded.replay(CONTENT).unwrap(), game.world().observe());
    let malformed = script("broken-script", json!({"world":opening()}));
    for command in ["resume", "replay"] {
        let error = failure(lab(command, &save).arg(&malformed).output().unwrap());
        assert!(
            error.starts_with(malformed.to_str().unwrap()) && error.contains("steps"),
            "{error}"
        );
    }
}

#[test]
fn starting_grants_use_the_designated_settler_even_with_a_lower_numbered_unit() {
    let mut content: Value = serde_json::from_str(CONTENT).unwrap();
    content["entries"]["guild_charter"]["effects"] =
        json!([{"kind":{"grant":"worker"},"amount":{"flat":1}}]);
    let mut world = opening();
    world["settler"]["id"] = json!(9);
    world["sources"] = json!(["guild_charter"]);
    world["units"] = json!([{"owner":7,"id":1,"kind":"settler","at":at(6)}]);
    let game = Session::new(serde_json::from_value(world).unwrap(), &content.to_string()).unwrap();
    let worker = game
        .world()
        .map()
        .units
        .iter()
        .find(|unit| unit.kind == sim::UnitKind::Worker)
        .unwrap();
    assert_eq!(worker.at.column, 1);
}

#[test]
fn interrupted_replacement_keeps_the_autosave_at_the_human_boundary() {
    let save = path("autosave");
    let file = script(
        "auto",
        json!({"world":opening(),"steps":[found(),end(),found(),end(),moved(1,&[1]),end()]}),
    );
    output(lab("run", &file).arg("--autosave").arg(&save));
    let before = fs::read(&save).unwrap();
    let interrupted = Command::new("bash")
        .args([
            "-c",
            "trap '' XFSZ; ulimit -f 1; exec \"$@\"",
            "limit",
            LAB,
            "run",
        ])
        .arg(expand())
        .arg("--save")
        .arg(&save)
        .output()
        .unwrap();
    assert!(failure(interrupted).contains("File too large"));
    assert_eq!(fs::read(&save).unwrap(), before);
    let play = output(&mut lab("resume", &save));
    assert_eq!(play["map"]["actor"], 7);
    assert_eq!(play["round"], 2);
    assert_eq!(play["gold"], 20);
}
