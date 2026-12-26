use eframe::egui::{Align, Button, Frame, Layout, Margin, RichText, ScrollArea, Ui};

use crate::app::{Action, App};
use crate::theme;

const ROUNDS_PER_PAGE: u32 = 10;

pub(crate) fn show(app: &mut App, ui: &mut Ui, actions: &mut Vec<Action>) {
    let frame = Frame::new()
        .fill(theme::SHADED_PAPER)
        .inner_margin(Margin::same(14));
    frame.show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        let latest = app.view.observation.round;
        ui.horizontal(|ui| {
            ui.label(theme::heading("Event log"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let page = &mut app.log.page;
                if *page < (latest - 1) / ROUNDS_PER_PAGE && ui.button("Earlier rounds").clicked() {
                    *page += 1;
                } else if *page > 0 && ui.button("Later rounds").clicked() {
                    *page -= 1;
                }
            });
        });
        ui.label(theme::quiet("Choose an event to see where it happened."));
        ui.add_space(8.0);
        let last = latest - app.log.page * ROUNDS_PER_PAGE;
        let first = last.saturating_sub(ROUNDS_PER_PAGE);
        let entries = &app.log.entries;
        let start = entries.partition_point(|entry| entry.round <= first);
        let end = entries.partition_point(|entry| entry.round <= last);
        ScrollArea::vertical()
            .id_salt(("log", last))
            .auto_shrink(false)
            .show(ui, |ui| {
                let groups = entries[start..end].chunk_by(|a, b| a.round == b.round);
                for group in groups.rev() {
                    ui.separator();
                    for entry in group {
                        let alert = &entry.alert;
                        let text = if entry.opening {
                            theme::strong(&alert.text).color(theme::OWN)
                        } else if alert.urgent {
                            theme::warning(&alert.text)
                        } else {
                            RichText::new(&alert.text).color(theme::INK)
                        };
                        ui.horizontal(|ui| {
                            if !entry.opening {
                                ui.add_space(16.0);
                            }
                            let button =
                                Button::new(text).frame_when_inactive(!entry.opening).wrap();
                            if ui.add(button).clicked() {
                                actions.push(Action::Visit(alert.location(&app.view, entry.at)));
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(theme::quiet(entry.at.to_string()));
                            });
                        });
                    }
                }
            });
    });
}
