use desktop::Selection;
use eframe::egui::{Color32, Key, Pos2, Rect, Vec2, vec2};
use sim::Hex;

use crate::measure::{Pair, contrast, lettering, measure, near, open_both_under};
use crate::table::{Hands, Table};
use crate::window::{Capture, LAPTOP, MONITOR};
use crate::{
    Game, OWN, PAPER, campaign_at, figures, marks, reasons, settler_of, settler_or_home, tokens,
    with_the_settler,
};

fn brightness(color: Color32) -> f32 {
    let [red, green, blue] = [color.r(), color.g(), color.b()].map(f32::from);
    0.299 * red + 0.587 * green + 0.114 * blue
}

fn average_brightness(capture: &Capture, disc: Rect) -> f32 {
    let inside = |at: &Pos2| at.distance(disc.center()) < disc.width() * 0.45;
    let pixels = capture.within(disc);
    let inside: Vec<_> = pixels
        .filter(|(at, _)| inside(&(at.to_vec2() / capture.pixels_per_point).to_pos2()))
        .map(|(_, color)| brightness(color))
        .collect();
    assert!(!inside.is_empty());
    inside.iter().sum::<f32>() / inside.len() as f32
}

fn is_drawn_with_an_edge(capture: &Capture, mark: Rect) -> bool {
    let radius = mark.width() / 2.0;
    let around = (0..24).map(|step| Vec2::angled(step as f32 * std::f32::consts::TAU / 24.0));
    let dark = (brightness(PAPER) + brightness(OWN)) / 2.0;
    let edged = around.filter(|&way| {
        let mut depths = (-4..=4).map(|step| radius + step as f32 * 0.25);
        depths.any(|depth| brightness(capture.at(mark.center() + way * depth)) < dark)
    });
    edged.count() >= 22 && capture.within(mark).any(|(_, color)| near(color, PAPER, 8))
}

fn clear_of_panels(table: &Table, mark: Rect) -> bool {
    let area = table.app().projection().area;
    let button = table.button("Show the minimap");
    area.shrink(8.0).contains_rect(mark) && !button.expand(2.0).intersects(mark)
}

fn site_with_most_to_say(game: &Game) -> Hex {
    let mut table = with_the_settler("most-to-say", game, vec2(1128.0, 752.0));
    let home = settler_of(game).at;
    let known: Vec<_> = game.seen().map.tiles.keys().copied().collect();
    let near = known.into_iter().filter(|&at| at.distance(home) < 12);
    let mut length = |at| {
        table.point(Hands::Keyboard, at);
        let lines = reasons(&table);
        lines.iter().map(|line| 40 + line.len()).sum::<usize>()
    };
    near.max_by_key(|&at| length(at)).unwrap()
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn real_window_shows_marks_and_every_reason() {
    let game = campaign_at(4, 30);
    let game = game.with_settler_at(settler_or_home(&game.seen())).unwrap();
    let settler = settler_of(&game);
    for (window, screen) in [("laptop", LAPTOP), ("monitor", MONITOR)] {
        let name = format!("window-sites-{window}");
        let Pair {
            mut stage,
            mut table,
            ..
        } = open_both_under(game.rules, &name, &game.session, screen);
        table.select(Hands::Keyboard, settler.at, Selection::Unit(settler.id));
        table.key(Key::V);
        measure(&stage, &mut table, &format!("sites-{window}"));
        let capture = stage.capture();
        let shown = marks(&table).into_iter();
        let shown: Vec<_> = shown
            .filter(|&(_, mark)| clear_of_panels(&table, mark))
            .collect();
        assert!(!shown.is_empty(), "{window}");
        for &(at, mark) in &shown {
            assert!(is_drawn_with_an_edge(&capture, mark), "{window}: {at}");
        }
        let lightest_unit = tokens(&table)
            .into_iter()
            .filter(|&token| clear_of_panels(&table, token))
            .map(|token| average_brightness(&capture, token))
            .fold(0.0, f32::max);
        let darkest_mark = shown
            .iter()
            .map(|&(_, mark)| average_brightness(&capture, mark))
            .fold(255.0, f32::min);
        println!(
            "{window}: {} marks, darkest {darkest_mark:.0}, lightest unit {lightest_unit:.0}, edge contrast {:.1}",
            shown.len(),
            contrast(OWN, PAPER)
        );
        assert!(darkest_mark - lightest_unit > 40.0, "{window}");

        let longest = site_with_most_to_say(&game);
        table.point(Hands::Keyboard, longest);
        let lines = reasons(&table);
        println!(
            "{window}: {longest} {:?} {lines:#?}",
            figures(&table, "At first")
        );
        measure(&stage, &mut table, &format!("sites-{window}-reasons"));
        let capture = stage.capture();
        for (text, rect) in table.texts() {
            if lines.contains(&text) {
                let found = lettering(&capture, rect);
                assert!(found.ink.is_positive() && found.contrast >= 4.5, "{text}");
            }
        }
        assert!(stage.close_game(), "the game closed cleanly");
    }
}
