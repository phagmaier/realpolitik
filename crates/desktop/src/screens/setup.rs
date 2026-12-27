use std::hash::{BuildHasher, RandomState};

use eframe::egui::{Button, Key, TextEdit, Ui, vec2};

use crate::theme;

const RANDOM_SEEDS: u64 = 1_000_000_000;

pub(crate) fn any_seed() -> u64 {
    RandomState::new().hash_one(()) % RANDOM_SEEDS
}

pub(crate) fn seed_in(text: &str) -> Result<Option<u64>, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let digits = text.chars().all(|letter| letter.is_ascii_digit());
    let seed = text.parse().ok().filter(|_| digits);
    seed.map(Some)
        .ok_or("A seed is a whole number of up to 19 digits.")
}

pub(crate) fn seed_field(ui: &mut Ui, seed: &mut String) -> bool {
    let label = ui.label("Seed");
    let field = TextEdit::singleline(seed)
        .desired_width(200.0)
        .hint_text("Any");
    let field = ui.add(field).labelled_by(label.id);
    field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter))
}

pub(crate) fn within_a_game(
    ui: &mut Ui,
    seed: &mut String,
    playing: u64,
    enabled: bool,
) -> Option<Option<u64>> {
    ui.label(theme::heading("New game"));
    ui.label(theme::quiet(format!(
        "This ends the game you are playing. Save it first to keep the current turn. Its world has seed {playing}."
    )));
    let mut start = None;
    ui.horizontal(|ui| {
        let entered = seed_field(ui, seed);
        let chosen = seed_in(seed);
        let button = Button::new("Start a new game").min_size(vec2(0.0, 28.0));
        let button = ui.add_enabled(enabled && chosen.is_ok(), button);
        match chosen {
            Ok(seed) if enabled && (entered || button.clicked()) => start = Some(seed),
            Ok(_) => {}
            Err(problem) => {
                ui.label(theme::warning(problem));
            }
        }
    });
    start
}

#[cfg(test)]
mod tests {
    use super::seed_in;

    #[test]
    fn a_seed_is_a_plain_number_or_left_to_chance() {
        assert_eq!(seed_in("  "), Ok(None));
        assert_eq!(seed_in(" 42 "), Ok(Some(42)));
        assert_eq!(
            seed_in("9999999999999999999"),
            Ok(Some(9_999_999_999_999_999_999))
        );
        for refused in ["-1", "+1", "1.5", "Tyre", "99999999999999999999"] {
            assert!(seed_in(refused).is_err(), "{refused}");
        }
    }
}
