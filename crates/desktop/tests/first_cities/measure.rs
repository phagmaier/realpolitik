use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread::sleep;
use std::time::Duration;

use eframe::egui::{Color32, Key, Rect, vec2};
use session::Session;
use sim::Hex;

use crate::table::{RULES, Table, fresh_folder};
use crate::window::{Capture, Display, Gesture, Stage, VirtualHands, wait_for};

const OWN: Color32 = Color32::from_rgb(0x1d, 0x4f, 0x91);
const INK: Color32 = Color32::from_rgb(0x1c, 0x28, 0x33);
const PAINT_PAUSE: Duration = Duration::from_millis(60);

pub fn near(a: Color32, b: Color32, tolerance: u8) -> bool {
    (0..3).all(|channel| a[channel].abs_diff(b[channel]) <= tolerance)
}

pub fn cursor_marks(capture: &Capture, table: &Table, hex: Hex) -> usize {
    let place = table.app().projection();
    let center = place.center_of(hex);
    let corners = place.corners(hex);
    (0..6)
        .filter(|&side| {
            let edge = corners[side].lerp(corners[(side + 1) % 6], 0.5);
            let on_line = center + (edge - center) * 0.94;
            place.area.contains(on_line) && near(capture.at(on_line), INK, 40)
        })
        .count()
}

pub fn luminance(color: Color32) -> f32 {
    let linear = |channel: u8| {
        let share = f32::from(channel) / 255.0;
        if share <= 0.040_45 {
            share / 12.92
        } else {
            ((share + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
}

pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub struct Lettering {
    pub ink: Rect,
    pub contrast: f32,
}

pub fn lettering(capture: &Capture, area: Rect) -> Lettering {
    let mut colors: BTreeMap<[u8; 4], usize> = BTreeMap::new();
    for (_, color) in capture.within(area) {
        *colors.entry(color.to_array()).or_default() += 1;
    }
    let (&[red, green, blue, _], _) = colors.iter().max_by_key(|&(_, count)| count).unwrap();
    let paper = Color32::from_rgb(red, green, blue);
    let mut ink = Rect::NOTHING;
    let mut strongest: f32 = 1.0;
    for (at, color) in capture.within(area.shrink(1.5)) {
        let contrast = contrast(color, paper);
        strongest = strongest.max(contrast);
        if contrast > 2.0 {
            ink.extend_with(at);
            ink.extend_with(at + vec2(1.0, 1.0));
        }
    }
    Lettering {
        ink,
        contrast: strongest,
    }
}

pub fn measure_labels(capture: &Capture, table: &Table, screen: &str) {
    let window = table.harness.ctx.content_rect();
    let (mut shortest, mut faintest, mut count) = (f32::INFINITY, f32::INFINITY, 0);
    for (name, rect) in table.texts() {
        assert!(window.contains_rect(rect), "{screen}: {name} at {rect}");
        let found = lettering(capture, rect);
        assert!(
            found.ink.is_positive(),
            "{screen}: {name} at {rect} is not drawn"
        );
        let edge = rect.shrink(0.5);
        let edge = Rect::from_min_max(
            (edge.min.to_vec2() * capture.pixels_per_point).to_pos2(),
            (edge.max.to_vec2() * capture.pixels_per_point).to_pos2(),
        );
        assert!(edge.contains_rect(found.ink), "{screen}: {name} is clipped");
        assert!(found.contrast >= 4.5, "{screen}: {name} {}", found.contrast);
        shortest = shortest.min(found.ink.height());
        faintest = faintest.min(found.contrast);
        count += 1;
    }
    println!(
        "{screen}: {count} texts inside the window, shortest {shortest} px, weakest contrast {faintest:.1}"
    );
}

pub struct Pair {
    pub stage: Stage,
    pub table: Table,
    pub hands: Rc<RefCell<VirtualHands>>,
    pub folder: PathBuf,
}

pub fn quicksave(session: &Session, folders: [&Path; 2]) {
    for folder in folders {
        fs::create_dir_all(folder).unwrap();
        session.save(&folder.join("quicksave.json")).unwrap();
    }
}

pub fn open_both(name: &str, prepared: &Session, screen: Display) -> Pair {
    open_both_under(RULES, name, prepared, screen)
}

pub fn open_both_under(rules: &str, name: &str, prepared: &Session, screen: Display) -> Pair {
    let mut pair = set_up_both(rules, name, prepared, screen);
    let Pair { stage, table, .. } = &mut pair;
    table.key(Key::F9);
    wait_for("the prepared game", || {
        let top_bar = lettering(&stage.capture(), table.button("Guide"));
        (top_bar.contrast >= 4.5).then_some(())
    });
    pair
}

pub fn set_up_both(rules: &str, name: &str, prepared: &Session, screen: Display) -> Pair {
    let folder = fresh_folder(name);
    let mut stage = Stage::open(&folder, screen);
    let shadow = folder.join("shadow");
    quicksave(prepared, [&shadow, &stage.saves()]);
    let size = vec2(screen.points.0 as f32, screen.points.1 as f32);
    let mut table = Table::setting_up(rules, shadow, size);
    let hands = Rc::new(RefCell::new(stage.hands()));
    stage.launch(rules);
    let button = table.button("Start a new game");
    let drawn = wait_for("the setup screen", || {
        let capture = stage.capture();
        near(capture.at(button.right_center() - vec2(12.0, 0.0)), OWN, 8).then_some(capture)
    });
    let (width, height) = screen.pixels();
    assert_eq!(
        (drawn.width, drawn.height),
        (width as usize, height as usize)
    );
    assert!(stage.game_uses_the_graphics_device());
    let mirror = hands.clone();
    table.mirror = Some(Box::new(move |gesture| {
        mirror.borrow_mut().perform(gesture)
    }));
    Pair {
        stage,
        table,
        hands,
        folder,
    }
}

pub fn measure(stage: &Stage, table: &mut Table, name: &str) {
    let kept = Path::new(env!("CARGO_TARGET_TMPDIR")).join("captures");
    fs::create_dir_all(&kept).unwrap();
    let corner = table.harness.ctx.content_rect().max;
    table.gesture(Gesture::Point(corner - vec2(314.0, 7.0)));
    table.settle();
    sleep(PAINT_PAUSE);
    stage.keep_capture(&kept.join(format!("{name}.png")));
    measure_labels(&stage.capture(), table, name);
}
