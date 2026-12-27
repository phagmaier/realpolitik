use std::fs;
use std::time::Instant;

use desktop::SHIPPED_RULES;
use eframe::egui::{Key, Modifiers};
use session::Session;

use crate::measure::{Pair, cursor_marks, measure, set_up_both};
use crate::table::{Hands, RULES, Table, opening};
use crate::window::{Display, Gesture, LAPTOP, MONITOR, Stage, wait_for};
use crate::{TWO_LUXURIES, begin};

const DIGITS: [Key; 10] = [
    Key::Num0,
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
    Key::Num8,
    Key::Num9,
];

fn type_seed(table: &mut Table, hands: Hands, seed: &str) {
    match hands {
        Hands::Pointer => {
            let field = table.field("Seed");
            table.click(field.center());
        }
        Hands::Keyboard => table.tab_to_field("Seed"),
    }
    for digit in seed.bytes() {
        table.gesture(Gesture::Key(
            Modifiers::NONE,
            DIGITS[usize::from(digit - b'0')],
        ));
    }
    table.type_text("Seed", seed);
}

fn start_and_end_a_turn(name: &str, screen: Display, hands: Hands, seed: u64) {
    let quick = opening(SHIPPED_RULES);
    let Pair {
        mut stage,
        mut table,
        ..
    } = set_up_both(SHIPPED_RULES, name, &quick, screen);
    measure(&stage, &mut table, &format!("{name}-empty"));
    type_seed(&mut table, hands, &seed.to_string());
    measure(&stage, &mut table, &format!("{name}-seeded"));
    let pressed = Instant::now();
    begin(&mut table, hands);
    wait_for("the new world", || {
        let marks = cursor_marks(&stage.capture(), &table, table.app().cursor());
        (marks == 6).then_some(())
    });
    println!("{name}: map within {} ms", pressed.elapsed().as_millis());
    measure(&stage, &mut table, &format!("{name}-world"));
    table.end_turn(Hands::Keyboard);
    same_turn(&stage, &table, "autosave 1.json");
    table.key(Key::F10);
    measure(&stage, &mut table, &format!("{name}-games"));
    assert!(stage.close_game(), "the game closed cleanly");
}

fn same_turn(stage: &Stage, table: &Table, save: &str) {
    let expected = fs::read(table.folder.join(save)).unwrap();
    wait_for("the same turn in the window", || {
        let saved = fs::read(stage.saves().join(save)).ok()?;
        (saved == expected).then_some(())
    });
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn a_campaign_starts_by_pointer_in_a_real_window() {
    start_and_end_a_turn("setup-laptop", LAPTOP, Hands::Pointer, 7);
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn a_campaign_starts_by_keyboard_in_a_real_window() {
    start_and_end_a_turn("setup-monitor", MONITOR, Hands::Keyboard, 40);
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn a_failed_setup_keeps_the_game_in_a_real_window() {
    let quick: Session = opening(RULES);
    let Pair {
        mut stage,
        mut table,
        ..
    } = set_up_both(RULES, "setup-refused", &quick, LAPTOP);
    begin(&mut table, Hands::Pointer);
    assert!(table.reads(TWO_LUXURIES));
    measure(&stage, &mut table, "setup-refused-first");
    table.key(Key::F9);
    table.end_turn(Hands::Keyboard);
    same_turn(&stage, &table, "autosave 1.json");
    table.key(Key::F10);
    begin(&mut table, Hands::Pointer);
    assert!(table.reads("Not started, so your game is unchanged."));
    measure(&stage, &mut table, "setup-refused-in-a-game");
    table.key(Key::F5);
    same_turn(&stage, &table, "quicksave.json");
    assert!(stage.close_game(), "the game closed cleanly");
}
