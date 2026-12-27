use std::path::Path;
use std::thread::sleep;
use std::time::Duration;

use desktop::Selection;
use eframe::egui::{Color32, Key, Pos2, Vec2, vec2};
use session::Session;
use sim::Hex;

use crate::closed_pass::{self, B};
use crate::measure::{Pair, lettering, measure, open_both};
use crate::table::{Hands, Table};
use crate::window::{Capture, LAPTOP, MONITOR, Stage};
use crate::{FAR, PASS, along, cut_off, hex, way_between};

const PAINT_PAUSE: Duration = Duration::from_millis(100);
const DARK: f32 = 135.0;
const PASS_ROAD: [Hex; 2] = [hex(3, 2), hex(4, 2)];
const BYPASS_ROAD: [Hex; 2] = [hex(3, 4), hex(4, 4)];
const CLOSED_ROAD: [Hex; 2] = [hex(5, 2), hex(6, 2)];

fn brightness(color: Color32) -> f32 {
    let [red, green, blue] = [color.r(), color.g(), color.b()].map(f32::from);
    0.299 * red + 0.587 * green + 0.114 * blue
}

fn is_dark(color: Color32) -> bool {
    brightness(color) < DARK
}

type Course = Vec<Pos2>;

fn course(table: &Table, ends: [Hex; 2]) -> Course {
    let ways = way_between(table, ends);
    let shares = (0..=48).map(|step| step as f32 / 96.0);
    shares.map(|share| along(&ways[0], share)).collect()
}

fn step(course: &Course, share: f32) -> (Pos2, Vec2) {
    let [before, after] = [-0.02, 0.02].map(|away| along(course, (share + away).clamp(0.0, 1.0)));
    (along(course, share), (after - before).normalized().rot90())
}

fn bed_and_edges(capture: &Capture, table: &Table, course: &Course) -> [f32; 3] {
    let radius = table.app().projection().radius;
    let (middle, across) = step(course, 0.6);
    let at = |share: f32| brightness(capture.at(middle + across * share * radius));
    let edges = [-1.0, 1.0].map(|side| {
        let near = (0..=40).map(|step| at(side * 0.13 * step as f32 / 40.0));
        near.fold(f32::MAX, f32::min)
    });
    [at(0.0) - at(0.3), edges[0], edges[1]]
}

fn dark_width(capture: &Capture, at: Pos2, across: Vec2, reach: f32) -> f32 {
    let step = 1.0 / capture.pixels_per_point;
    let steps = (reach / step) as i32;
    let run = |way: f32| {
        let offsets = (0..steps).map(|index| (index as f32 + 0.5) * step * way);
        let dark = offsets.take_while(|&offset| is_dark(capture.at(at + across * offset)));
        dark.count() as f32 * step
    };
    run(1.0) + run(-1.0)
}

fn widths(capture: &Capture, table: &Table, course: &Course) -> Vec<f32> {
    let reach = table.app().projection().radius * 0.2;
    let shares = (0..=24).map(|index| 0.05 + index as f32 / 24.0 * 0.85);
    let steps = shares.map(|share| step(course, share));
    steps
        .map(|(at, across)| dark_width(capture, at, across, reach))
        .collect()
}

fn typical(widths: &[f32]) -> f32 {
    let mut widths = widths.to_vec();
    widths.sort_by(f32::total_cmp);
    widths[widths.len() / 2]
}

fn broken(widths: &[f32]) -> f32 {
    let gaps = widths.iter().filter(|&&width| width < 0.6).count();
    gaps as f32 / widths.len() as f32
}

fn photograph(stage: &Stage, table: &mut Table, name: &str) -> Capture {
    let corner = table.harness.ctx.content_rect().max;
    table.gesture(crate::window::Gesture::Point(corner - vec2(318.0, 7.0)));
    table.settle();
    sleep(PAINT_PAUSE);
    let kept = Path::new(env!("CARGO_TARGET_TMPDIR")).join("captures");
    std::fs::create_dir_all(&kept).unwrap();
    stage.keep_capture(&kept.join(format!("{name}.png")));
    stage.capture()
}

fn measure_map_texts(capture: &Capture, table: &Table, name: &str) {
    let mut faintest = f32::INFINITY;
    let texts = table.map_texts();
    for (text, rect) in &texts {
        assert!(rect.is_positive(), "{name}: {text:?} at {rect}");
        let found = lettering(capture, *rect);
        assert!(found.contrast >= 4.5, "{name}: {text} {}", found.contrast);
        faintest = faintest.min(found.contrast);
    }
    println!(
        "{name}: {} texts on the map, weakest contrast {faintest:.1}",
        texts.len()
    );
}

fn load(stage: &Stage, table: &mut Table, game: &Session) {
    for folder in [&table.folder, &stage.saves()] {
        game.save(&folder.join("quicksave.json")).unwrap();
    }
    table.key(Key::F9);
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn real_window_tells_every_kind_of_link_apart_in_gray() {
    for (size, screen) in [("laptop", LAPTOP), ("monitor", MONITOR)] {
        let open = closed_pass::opened(&closed_pass::with_bypass());
        let Pair {
            mut stage,
            mut table,
            ..
        } = open_both(&format!("window-network-{size}"), &open, screen);
        table.key(Key::N);
        let [pass, bypass] = [PASS_ROAD, BYPASS_ROAD].map(|ends| course(&table, ends));
        table.key(Key::N);
        let capture = photograph(&stage, &mut table, &format!("network-{size}-roads"));
        let road = widths(&capture, &table, &pass);
        let [lighter, upper, lower] = bed_and_edges(&capture, &table, &pass);
        println!(
            "{size}, road: {lighter:.0} lighter than its land, edges {upper:.0} and {lower:.0}"
        );
        assert!(lighter > 15.0 && upper.max(lower) < DARK);
        measure_map_texts(&capture, &table, "roads");
        table.key(Key::N);
        table.key(Key::Y);
        let capture = photograph(&stage, &mut table, &format!("network-{size}-open"));
        measure_map_texts(&capture, &table, "connections and yields");
        table.key(Key::Y);
        let capture = photograph(&stage, &mut table, &format!("network-{size}-open-plain"));
        let used = widths(&capture, &table, &pass);
        let unused = widths(&capture, &table, &bypass);
        measure(&stage, &mut table, &format!("network-{size}-empire"));

        load(&stage, &mut table, &cut_off());
        table.key(Key::Escape);
        let capture = photograph(&stage, &mut table, &format!("network-{size}-closed"));
        measure_map_texts(&capture, &table, "closed pass");
        let closed = widths(&capture, &table, &course(&table, CLOSED_ROAD));
        for (name, widths) in [
            ("road", &road),
            ("used", &used),
            ("unused", &unused),
            ("closed", &closed),
        ] {
            let (width, gaps) = (typical(widths), broken(widths));
            println!("{size}, {name}: {width:.1} points dark across, {gaps:.2} of it gaps");
        }
        assert!(broken(&used) == 0.0 && broken(&unused) == 0.0);
        assert!(typical(&used) > 1.8 * typical(&unused));
        assert_eq!(
            typical(&road),
            0.0,
            "a road is pale until it carries something"
        );
        assert!(broken(&closed) > 0.15 && typical(&closed) > 0.0);
        table.select(Hands::Keyboard, FAR, Selection::City(B));
        table.point(Hands::Keyboard, PASS);
        measure(&stage, &mut table, &format!("network-{size}-city"));
        table.key(Key::F1);
        measure(&stage, &mut table, &format!("network-{size}-guide"));
        assert!(stage.close_game(), "the game closed cleanly");
    }
}
