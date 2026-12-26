use eframe::egui::{Color32, Frame, Margin, Stroke, Ui};

use crate::app::{Action, App};
use crate::theme;

pub(crate) fn show(app: &App, ui: &mut Ui, actions: &mut Vec<Action>) {
    let frame = Frame::new()
        .fill(theme::SHADED_PAPER)
        .inner_margin(Margin::same(14));
    frame.show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        ui.label(theme::heading("Settings"));
        ui.label(theme::quiet(
            "Kept on this computer and used by every game. They are not part of a save.",
        ));
        if let Some(problem) = app.settings.problem() {
            ui.label(theme::warning(problem));
        }
        ui.add_space(8.0);
        let boxes = &mut ui.visuals_mut().widgets.inactive;
        boxes.bg_fill = Color32::WHITE;
        boxes.bg_stroke = Stroke::new(1.0, theme::SOFT_INK);
        let mut choices = app.settings.choices();
        let label = "Move on to the next decision automatically";
        if ui.checkbox(&mut choices.move_on, label).changed() {
            actions.push(Action::Choose(choices));
        }
        ui.label(theme::quiet(
            "When your order leaves a unit nothing to do, the game goes where the blue button leads. Press or scroll at once to stay.",
        ));
    });
}
