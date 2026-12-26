#[allow(dead_code)]
#[path = "../first_cities/window.rs"]
mod window;
#[allow(dead_code)]
#[path = "../../../lab/tests/scale/world.rs"]
mod world;

use std::fs::{self, File};
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use eframe::egui::{Color32, Key, Modifiers, PointerButton, Pos2, pos2};
use window::{Capture, Gesture, LAPTOP, Stage, VirtualHands, wait_for};
use world::{Holdings, write_save_with_history};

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

fn processor_time(stage: &Stage) -> f64 {
    let stat = fs::read_to_string(stage.game_facts().join("stat")).unwrap();
    let fields: Vec<_> = stat.rsplit_once(") ").unwrap().1.split(' ').collect();
    let ticks: f64 = fields[11..13]
        .iter()
        .map(|field| field.parse::<f64>().unwrap())
        .sum();
    ticks * CLOCK_TICK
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
    pos2(750.0 - along, 650.0 - along * 0.8)
}

fn drag(hands: &mut VirtualHands, time: Duration) {
    hands.perform(Gesture::Point(sweep(Duration::ZERO)));
    hands.perform(Gesture::Button(PointerButton::Primary, true));
    let started = Instant::now();
    while started.elapsed() < time {
        hands.send(Gesture::Point(sweep(started.elapsed())));
        sleep(POINTER_STEP);
    }
    hands.perform(Gesture::Button(PointerButton::Primary, false));
}

fn measure_panning(stage: &Stage, hands: &mut VirtualHands, log: &Path, name: &str) {
    let already = frames(log).len();
    let busy_before = processor_time(stage);
    drag(hands, PANNING);
    let busy = processor_time(stage) - busy_before;
    let drawn = frames(log).split_off(already + 1);
    let gaps = drawn
        .windows(2)
        .map(|pair| elapsed(pair[0].finished, pair[1].finished));
    println!("{name}: {} frames", drawn.len());
    println!("  between frames: {}", spread(gaps.collect()));
    println!(
        "  drawing one: {}",
        spread(drawn.iter().map(|frame| frame.work).collect())
    );
    println!(
        "  processor time: {:.1} ms a frame",
        busy / drawn.len() as f64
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
    write_save_with_history(&save, &Holdings::shipped());
    let log = folder.join("frames.log");
    stage.launch_with(|game| {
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
    for _ in 0..DRAGS_INLAND {
        drag(&mut hands, ONE_WAY);
    }
    sleep(SETTLING);
    println!("full screen on {}", stage.renderer());
    println!("peak memory after loading: {} MiB", peak_memory(&stage));
    for (name, zoom_steps) in [("usual zoom", 0), ("zoomed out", ZOOM_STEPS_TO_SMALLEST)] {
        for _ in 0..zoom_steps {
            key(&mut hands, Modifiers::NONE, Key::Minus);
        }
        sleep(SETTLING);
        stage.keep_capture(&folder.join(format!("{name}.png")));
        measure_panning(&stage, &mut hands, &log, name);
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
    assert!(stage.close_game(), "the game closed cleanly");
}
