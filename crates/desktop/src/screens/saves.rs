use std::path::PathBuf;

use eframe::egui::{Button, Frame, Margin, ScrollArea, TextEdit, Ui, vec2};

use super::setup;
use crate::app::{Action, App};
use crate::saves::{self, Saves};
use crate::theme;

const NEW_GAME_ROOM: f32 = 130.0;

pub(crate) fn show(app: &mut App, ui: &mut Ui, actions: &mut Vec<Action>) {
    let frame = Frame::new()
        .fill(theme::SHADED_PAPER)
        .inner_margin(Margin::same(14));
    frame.show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        saved_games(app, ui, actions);
        ui.add_space(12.0);
        let (playing, enabled) = (app.view.seed, app.accepts_orders());
        let start = setup::within_a_game(ui, &mut app.seed, playing, enabled);
        actions.extend(start.map(Action::Start));
    });
}

fn saved_games(app: &mut App, ui: &mut Ui, actions: &mut Vec<Action>) {
    ui.label(theme::heading("Saved games"));
    if let Some(problem) = app.saves.problem() {
        ui.label(theme::warning(problem));
        return;
    }
    ui.label(theme::quiet(
        "The game saves itself each time your turn starts. F5 saves quickly and F9 loads that save.",
    ));
    ui.add_space(8.0);
    save_as(app, ui, actions);
    ui.add_space(8.0);
    if app.saves.games().is_empty() {
        ui.label("No saved games yet. End a turn or save one here.");
    }
    let height = ui.available_height() - NEW_GAME_ROOM;
    let load = list(&app.saves, app.accepts_orders(), height, ui);
    actions.extend(load.map(Action::Load));
}

pub(crate) fn list(saves: &Saves, enabled: bool, height: f32, ui: &mut Ui) -> Option<PathBuf> {
    let mut chosen = None;
    let area = ScrollArea::vertical().auto_shrink(false).max_height(height);
    area.show(ui, |ui| {
        for game in saves.games() {
            ui.horizontal(|ui| {
                let name = saves::label(&game.path);
                let load = Button::new("Load").min_size(vec2(64.0, 28.0));
                let load = ui.add_enabled(enabled, load);
                if load.accessible_name(format!("Load {name}")).clicked() {
                    chosen = Some(game.path.clone());
                }
                ui.label(theme::strong(name));
                ui.label(theme::quiet(game.age()));
            });
        }
    });
    chosen
}

fn save_as(app: &mut App, ui: &mut Ui, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        let label = ui.label("Name");
        let field = TextEdit::singleline(&mut app.save_name).desired_width(240.0);
        ui.add(field).labelled_by(label.id);
        let target = app.saves.named(&app.save_name);
        let replaces = target.as_ref().is_ok_and(|path| app.saves.exists(path));
        let text = if replaces {
            "Replace this save"
        } else {
            "Save game"
        };
        let button = Button::new(text).min_size(vec2(0.0, 28.0));
        let allowed = target.is_ok() && app.accepts_orders();
        let button = ui.add_enabled(allowed, button);
        match target {
            Ok(path) if button.clicked() => actions.push(Action::Save(path)),
            Err(problem) if !app.save_name.is_empty() => {
                ui.label(theme::warning(problem));
            }
            _ => {}
        }
    });
}
