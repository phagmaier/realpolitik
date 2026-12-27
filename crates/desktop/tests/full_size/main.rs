#[allow(dead_code)]
#[path = "../first_cities/window.rs"]
mod window;
#[allow(dead_code)]
#[path = "../../../lab/tests/scale/world.rs"]
mod world;

use std::fs::{self, File};
use std::path::Path;
use std::thread::{scope, sleep};
use std::time::{Duration, Instant};

use eframe::egui::{Color32, Key, Modifiers, PointerButton, Pos2, Rect, pos2};
use session::Session;
use sim::Order;
use window::{Capture, Gesture, LAPTOP, Stage, VirtualHands, wait_for};
use world::{HUMAN, Holdings, write_save_with_history};

const PANNING: Duration = Duration::from_secs(10);
const POINTER_STEP: Duration = Duration::from_millis(4);
const POINTS_PER_SECOND: f32 = 500.0;
const SWEEP: f32 = 500.0;
const ONE_WAY: Duration = Duration::from_secs(1);
const DRAGS_INLAND: usize = 2;
const SETTLING: Duration = Duration::from_millis(500);
const ZOOM_STEPS_TO_SMALLEST: usize = 4;
const MIDDLE: Pos2 = pos2(564.0, 376.0);
const DAY: f64 = 86_400_000.0;
const CLOCK_TICK: f64 = 10.0;
const MOVES: usize = 20;
const MARKED: Color32 = Color32::from_rgb(0xf4, 0xb9, 0x1f);

fn key(hands: &mut VirtualHands, modifiers: Modifiers, key: Key) {
    hands.perform(Gesture::Key(modifiers, key));
}

fn difference(a: &Capture, b: &Capture) -> f32 {
    let spots = (0..a.height).step_by(20);
    let spots = spots.flat_map(|y| (0..a.width).step_by(20).map(move |x| (x, y)));
    let changed: Vec<_> = spots.map(|(x, y)| a.pixel(x, y) != b.pixel(x, y)).collect();
    changed.iter().filter(|&&changed| changed).count() as f32 / changed.len() as f32
}

fn milliseconds(clock: &str) -> f64 {
    let parts = clock.split(':').map(|part| part.parse::<f64>().unwrap());
    1000.0 * parts.reduce(|total, part| 60.0 * total + part).unwrap()
}

struct Frame {
    finished: f64,
    work: f64,
}

fn frames(log: &Path) -> Vec<Frame> {
    let mut drawn = Vec::new();
    let mut go_ahead = None;
    for line in fs::read_to_string(log).unwrap().lines() {
        let Some((clock, message)) = line.trim_start_matches('[').split_once(']') else {
            continue;
        };
        let from_driver = message.contains("{mesa egl surface queue}");
        if message.contains(" wl_callback#") && message.contains(".done(") && !from_driver {
            go_ahead = Some(milliseconds(clock));
        } else if message.ends_with(".commit()") && from_driver {
            let finished = milliseconds(clock);
            if let Some(started) = go_ahead.take() {
                let work = elapsed(started, finished);
                drawn.push(Frame { finished, work });
            }
        }
    }
    drawn
}

fn elapsed(from: f64, to: f64) -> f64 {
    (to - from).rem_euclid(DAY)
}

fn spread(mut times: Vec<f64>) -> String {
    times.sort_by(f64::total_cmp);
    let ranked = |percent: usize| times[(times.len() * percent).div_ceil(100) - 1];
    let [median, high, slowest] = [50, 95, 100].map(ranked);
    format!("median {median:.1} ms, p95 {high:.1} ms, slowest {slowest:.1} ms")
}

struct Effort {
    processor_time: f64,
    page_faults: f64,
}

fn effort(stage: &Stage) -> Effort {
    let stat = fs::read_to_string(stage.game_facts().join("stat")).unwrap();
    let fields: Vec<_> = stat.rsplit_once(") ").unwrap().1.split(' ').collect();
    let [page_faults, in_game, in_kernel] =
        [7, 11, 12].map(|index: usize| fields[index].parse::<f64>().unwrap());
    Effort {
        processor_time: (in_game + in_kernel) * CLOCK_TICK,
        page_faults,
    }
}

fn peak_memory(stage: &Stage) -> u64 {
    let status = fs::read_to_string(stage.game_facts().join("status")).unwrap();
    let mut lines = status.lines();
    let peak = lines.find_map(|line| line.strip_prefix("VmHWM:")).unwrap();
    let kilobytes: u64 = peak.trim().trim_end_matches(" kB").parse().unwrap();
    kilobytes / 1024
}

fn sweep(since: Duration) -> Pos2 {
    let traveled = since.as_secs_f32() * POINTS_PER_SECOND;
    let along = traveled % (2.0 * SWEEP);
    let along = along.min(2.0 * SWEEP - along);
    pos2(750.0 - along, 560.0 - along * 0.8)
}

fn moves(game: &mut Session) -> Vec<Vec<Key>> {
    let mut units = game.world().map().units.clone();
    units.sort_by_key(|unit| unit.id);
    units[..2 * MOVES]
        .iter()
        .copied()
        .map(|unit| {
            let map = game.world().map();
            let mut keys = vec![Key::Enter];
            let ways = map.journeys(unit);
            let farthest = ways
                .destinations()
                .filter(|&(to, turns)| turns == 0 && to != unit.at && !ways.is_uncertain(to))
                .max_by_key(|&(to, _)| unit.at.distance(to));
            if let Some((to, _)) = farthest {
                let order = Order::Move {
                    unit: unit.id,
                    path: ways.route(to),
                };
                game.play(HUMAN, &order).unwrap();
                let horizontal = if unit.at.column < to.column {
                    Key::ArrowRight
                } else {
                    Key::ArrowLeft
                };
                let vertical = if unit.at.row < to.row {
                    Key::ArrowDown
                } else {
                    Key::ArrowUp
                };
                keys.extend((0..unit.at.column.abs_diff(to.column)).map(|_| horizontal));
                keys.extend((0..unit.at.row.abs_diff(to.row)).map(|_| vertical));
                keys.extend([Key::C, Key::M]);
            }
            keys
        })
        .collect()
}

fn selection_span(capture: &Capture) -> f32 {
    let map = Rect::from_min_max(pos2(0.0, 50.0), pos2(800.0, 752.0));
    let mut bounds = Rect::NOTHING;
    for (at, color) in capture.within(map) {
        if color == MARKED {
            bounds.extend_with(at);
        }
    }
    bounds.size().max_elem().max(0.0) / capture.pixels_per_point
}

fn drag(hands: &mut VirtualHands, time: Duration, orders: &[Vec<Key>]) {
    hands.perform(Gesture::Point(sweep(Duration::ZERO)));
    hands.perform(Gesture::Button(PointerButton::Primary, true));
    let started = Instant::now();
    let mut next = 0;
    while started.elapsed() < time {
        let since = started.elapsed();
        if next < orders.len() && since >= time * next as u32 / orders.len() as u32 {
            for &key in &orders[next] {
                hands.send(Gesture::Key(Modifiers::NONE, key));
            }
            next += 1;
        }
        hands.send(Gesture::Point(sweep(since)));
        sleep(POINTER_STEP);
    }
    hands.perform(Gesture::Button(PointerButton::Primary, false));
}

fn measure_panning(
    stage: &Stage,
    hands: &mut VirtualHands,
    log: &Path,
    name: &str,
    radius: f32,
    orders: &[Vec<Key>],
) {
    let already = frames(log).len();
    let before = effort(stage);
    let spans = scope(|threads| {
        let samples = threads.spawn(|| {
            let start = Instant::now();
            [1, 5, 9, 13, 17].map(|index| {
                let ordered = PANNING * index / MOVES as u32;
                [240, 380, 460].map(|ms| {
                    let during = ordered + Duration::from_millis(ms);
                    sleep(during.saturating_sub(start.elapsed()));
                    selection_span(&stage.capture())
                })
            })
        });
        drag(hands, PANNING, orders);
        samples.join().unwrap()
    });
    let after = effort(stage);
    let drawn = frames(log).split_off(already + 1);
    let gaps = drawn
        .windows(2)
        .map(|pair| elapsed(pair[0].finished, pair[1].finished));
    println!("{name}: {} frames", drawn.len());
    println!("  span of the selected token and its hex, in points: {spans:?}");
    println!("  between frames: {}", spread(gaps.collect()));
    println!(
        "  drawing one: {}",
        spread(drawn.iter().map(|frame| frame.work).collect())
    );
    println!(
        "  processor time: {:.1} ms a frame",
        (after.processor_time - before.processor_time) / drawn.len() as f64
    );
    let faults = (after.page_faults - before.page_faults) / drawn.len() as f64;
    println!("  page faults: {faults:.0} a frame");
    assert!(faults < 100.0, "memory is kept from one frame to the next");
    assert!(
        spans.iter().any(|spans| {
            spans.array_windows().any(|&[early, late]| {
                early > 2.5 * radius && late > radius && early - late > 0.4 * radius
            })
        }),
        "the selected unit was never seen approaching its destination"
    );
}

#[test]
#[ignore = "needs a graphics device and the window-check shell; run alone"]
fn measure_panning_across_a_full_size_world() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("full-size");
    let _ = fs::remove_dir_all(&folder);
    let mut stage = Stage::open(&folder, LAPTOP);
    fs::create_dir_all(stage.saves()).unwrap();
    let save = stage.saves().join("quicksave.json");
    let holdings = Holdings::first_cities();
    write_save_with_history(&save, &holdings);
    let mut expected = Session::load(&save, &holdings.rules).unwrap();
    let orders = moves(&mut expected);
    let log = folder.join("frames.log");
    stage.launch_with(&holdings.rules, |game| {
        game.env("WAYLAND_DEBUG", "client")
            .stderr(File::create(&log).unwrap());
    });
    let mut hands = stage.hands();
    wait_for("the window", || {
        (stage.capture().at(MIDDLE) != Color32::BLACK).then_some(())
    });
    key(&mut hands, Modifiers::NONE, Key::F11);
    wait_for("full screen", || stage.is_full_screen().then_some(()));
    assert!(stage.game_uses_the_graphics_device());
    sleep(SETTLING);
    let opening = stage.capture();
    key(&mut hands, Modifiers::NONE, Key::F9);
    wait_for("the full-size world", || {
        (difference(&opening, &stage.capture()) > 0.3).then_some(())
    });
    key(&mut hands, Modifiers::NONE, Key::Y);
    key(&mut hands, Modifiers::NONE, Key::N);
    for _ in 0..DRAGS_INLAND {
        drag(&mut hands, ONE_WAY, &[]);
    }
    sleep(SETTLING);
    println!("full screen on {}", stage.renderer());
    println!("peak memory after loading: {} MiB", peak_memory(&stage));
    let zooms = [
        ("usual zoom", 0, 36.0),
        ("zoomed out", ZOOM_STEPS_TO_SMALLEST, 18.0),
    ];
    for ((name, zoom_steps, radius), orders) in zooms.into_iter().zip(orders.chunks(MOVES)) {
        for _ in 0..zoom_steps {
            key(&mut hands, Modifiers::NONE, Key::Minus);
        }
        sleep(SETTLING);
        stage.keep_capture(&folder.join(format!("{name}.png")));
        measure_panning(&stage, &mut hands, &log, name, radius, orders);
    }

    let autosave = stage.saves().join("autosave 1.json");
    let written = || {
        fs::metadata(&autosave)
            .and_then(|file| file.modified())
            .ok()
    };
    key(&mut hands, Modifiers::SHIFT, Key::Enter);
    let first = wait_for("the autosave before the turn", written);
    wait_for("the autosave after the turn", || {
        written().filter(|&later| later != first)
    });
    sleep(SETTLING);
    println!("peak memory after a turn: {} MiB", peak_memory(&stage));
    let played = Session::load(&autosave, &holdings.rules).unwrap();
    for unit in &expected.world().map().units {
        let actual = played.world().map().unit(unit.id).unwrap();
        assert_eq!(actual.at, unit.at, "unit {}", unit.id.0);
    }
    let moved = orders.iter().filter(|keys| keys.contains(&Key::M)).count();
    println!("{moved} units moved to their expected tiles while panning");
    assert!(stage.close_game(), "the game closed cleanly");
}
