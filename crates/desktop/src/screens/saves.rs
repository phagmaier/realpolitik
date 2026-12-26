use eframe::egui::{Button, Frame, Margin, ScrollArea, TextEdit, Ui, vec2};

use crate::app::{Action, App};
use crate::saves;
use crate::theme;

pub(crate) fn show(app: &mut App, ui: &mut Ui, actions: &mut Vec<Action>) {
    let frame = Frame::new()
        .fill(theme::SHADED_PAPER)
        .inner_margin(Margin::same(14));
    frame.show(ui, |ui| {
        ui.set_min_size(ui.available_size());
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
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for game in app.saves.games() {
                ui.horizontal(|ui| {
                    let name = saves::label(&game.path);
                    let load = Button::new("Load").min_size(vec2(64.0, 28.0));
                    let load = ui.add_enabled(app.accepts_orders(), load);
                    if load.accessible_name(format!("Load {name}")).clicked() {
                        actions.push(Action::Load(game.path.clone()));
                    }
                    ui.label(theme::strong(name));
                    ui.label(theme::quiet(game.age()));
                });
            }
        });
    });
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
