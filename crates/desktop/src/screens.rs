pub(crate) mod choices;
pub(crate) mod city;
pub(crate) mod guide;
pub(crate) mod log;
mod network;
mod overview;
mod parts;
pub(crate) mod research;
pub(crate) mod saves;
pub(crate) mod settings;
pub(crate) mod setup;
mod site;
mod unit;

use eframe::egui::{
    Align, Area, Button, Frame, Id, Layout, Margin, Order as Layer, Panel, Popup, Rect, RichText,
    ScrollArea, Stroke, Ui, Vec2, pos2, vec2,
};
use sim::{Quantity, Yield};

use crate::app::{Action, App, Page, Screen, Selection};
use crate::changes::output_of;
use crate::decisions;
use crate::{symbols, theme, wording};

const SIDE_WIDTH: f32 = 320.0;
const TOP_HEIGHT: f32 = 40.0;
const ALERT_WIDTH: f32 = 290.0;
const ALERT_MARGIN: f32 = 10.0;

pub(crate) fn top_bar(app: &App, ui: &mut Ui, actions: &mut Vec<Action>) {
    let frame = Frame::new()
        .fill(theme::PAPER)
        .inner_margin(Margin::symmetric(10, 5));
    Panel::top("empire")
        .exact_size(TOP_HEIGHT)
        .frame(frame)
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                empire_yield(app, ui, Yield::Gold, actions);
                empire_yield(app, ui, Yield::Science, actions);
                empire_yield(app, ui, Yield::Culture, actions);
                ui.separator();
                let research = ui.add(Button::new(research_summary(app)));
                if research.on_hover_text("Technology tree (T)").clicked() {
                    actions.push(Action::Show(Screen::Research));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let guide = match app.screen {
                        Screen::Guide(page) => page,
                        _ => Page::Controls,
                    };
                    for (label, hint, screen) in [
                        (
                            "Guide",
                            "Controls and map symbols (F1)",
                            Screen::Guide(guide),
                        ),
                        ("Settings", "Settings (F2)", Screen::Settings),
                        ("Games", "New game, save and load (F10)", Screen::Saves),
                        ("Log", "Event log by round (L)", Screen::Log),
                    ] {
                        let button = Button::selectable(app.screen == screen, label);
                        if ui.add(button).on_hover_text(hint).clicked() {
                            actions.push(Action::Show(screen));
                        }
                    }
                    let yields = Button::selectable(app.show_yields, "Yields");
                    let yields = ui
                        .add(yields)
                        .on_hover_text("Show what each hex yields (Y)");
                    if yields.clicked() {
                        actions.push(Action::ToggleYields);
                    }
                    let connections = Button::selectable(app.show_connections, "Connections");
                    let connections = ui
                        .add(connections)
                        .on_hover_text("Show which roads connect your cities (N)");
                    if connections.clicked() {
                        actions.push(Action::ToggleConnections);
                    }
                    ui.separator();
                    ui.label(theme::strong(format!(
                        "Round {}",
                        app.view.observation.round
                    )));
                });
            });
        });
}

fn research_summary(app: &App) -> String {
    let research = &app.view.observation.research;
    match research.queue.front() {
        Some(id) => format!(
            "{}: {}",
            wording::title(id),
            wording::estimate(research.turns)
        ),
        None => "No research chosen".into(),
    }
}

fn empire_yield(app: &App, ui: &mut Ui, kind: Yield, actions: &mut Vec<Action>) {
    let observation = &app.view.observation;
    let cities = &observation.cities;
    let income = cities.iter().fold(Quantity::default(), |sum, city| {
        sum + output_of(&city.output, kind)
    });
    parts::icon(ui, symbols::of_yield(kind), 8.0, theme::INK);
    let name = wording::yield_name(kind);
    let text = match kind {
        Yield::Gold => format!(
            "{} ({})",
            wording::amount(observation.gold),
            wording::signed(income)
        ),
        _ => wording::signed(income),
    };
    let total = parts::named(
        ui.add(Button::new(theme::strong(text))),
        &format!("Empire {name}"),
    );
    Popup::from_toggle_button_response(&total)
        .width(260.0)
        .show(|ui| {
            ui.set_width(260.0);
            ui.label(theme::strong(format!(
                "{} each turn",
                wording::capitalized(name)
            )));
            for city in cities {
                let amount = wording::signed(output_of(&city.output, kind));
                let label = format!("{}  {amount}", city.name);
                if ui.button(label).clicked() {
                    actions.push(Action::Visit(decisions::Place::City(city.city)));
                    actions.push(Action::Explain(kind));
                }
            }
            if cities.is_empty() {
                ui.label(theme::quiet("Found a city to start collecting."));
            } else {
                parts::row(ui, theme::strong("Total"), wording::signed(income));
            }
            if kind == Yield::Culture {
                ui.label(theme::quiet("Each city spends its own culture on land."));
            }
        });
}

pub(crate) fn side_panel(app: &mut App, ui: &mut Ui, actions: &mut Vec<Action>) {
    let frame = Frame::new()
        .fill(theme::PAPER)
        .inner_margin(Margin::same(12));
    Panel::right("side")
        .exact_size(SIDE_WIDTH)
        .resizable(false)
        .frame(frame)
        .show(ui, |ui| {
            Panel::bottom("next")
                .frame(Frame::new().fill(theme::PAPER))
                .show_separator_line(false)
                .show(ui, |ui| next_step(app, ui, actions));
            let content = (app.screen, app.selection);
            ScrollArea::vertical()
                .id_salt("details")
                .auto_shrink(false)
                .show(ui, |ui| match content {
                    (Screen::Research, _) => research::details(app, ui),
                    (Screen::Log | Screen::Saves | Screen::Settings | Screen::Guide(_), _)
                    | (_, Selection::Nothing) => overview::show(app, ui, actions),
                    (Screen::Map, Selection::Unit(_)) => unit::show(app, ui, actions),
                    (Screen::Map, Selection::City(_)) => city::show(app, ui, actions),
                });
        });
}

fn next_step(app: &App, ui: &mut Ui, actions: &mut Vec<Action>) {
    ui.separator();
    if let Some(notice) = app.notice() {
        ui.label(theme::warning(notice));
    }
    let waiting = app.waiting();
    let next = app.next_decision();
    let label = match next {
        _ if app.rivals_are_moving() => "Rivals are moving…".into(),
        Some(place) => decisions::prompt(&app.view, place),
        None => "End turn".into(),
    };
    let text = RichText::new(label)
        .font(theme::bold(18.0))
        .color(eframe::egui::Color32::WHITE);
    let button = Button::new(text)
        .fill(theme::OWN)
        .stroke(Stroke::new(1.0, theme::OWN_PRESSED))
        .min_size(vec2(ui.available_width(), 46.0));
    if ui.add_enabled(app.accepts_orders(), button).clicked() {
        actions.push(Action::Proceed);
    }
    ui.horizontal(|ui| {
        ui.set_min_height(28.0);
        if waiting.is_empty() || app.rivals_are_moving() {
            ui.label(theme::quiet("Enter does the same."));
            return;
        }
        let count = waiting.len();
        let plural = if count == 1 { "" } else { "s" };
        ui.label(theme::quiet(format!("{count} decision{plural} waiting.")));
        let skip = Button::new("End turn anyway").min_size(vec2(0.0, 26.0));
        let skip = ui.add_enabled(app.accepts_orders(), skip);
        if skip.on_hover_text("Shift+Enter").clicked() {
            actions.push(Action::EndTurn);
        }
    });
}

pub(crate) fn alerts(app: &App, ui: &Ui, area: Rect, actions: &mut Vec<Action>) {
    if app.alerts.is_empty() && app.log.current().next().is_none() {
        return;
    }
    let id = Id::unique("alerts");
    let left = area.min + vec2(ALERT_MARGIN, ALERT_MARGIN);
    let size = ui.ctx().memory(|memory| memory.area_rect(id));
    let on_the_left = Rect::from_min_size(left, size.map_or(Vec2::ZERO, |rect| rect.size()));
    let cursor = app.projection().bounds_of(app.cursor);
    let corner = if on_the_left.intersects(cursor) {
        pos2(area.right() - ALERT_MARGIN - ALERT_WIDTH, left.y)
    } else {
        left
    };
    Area::new(id)
        .order(Layer::Middle)
        .fixed_pos(corner)
        .show(ui.ctx(), |ui| {
            ui.set_width(ALERT_WIDTH);
            let tallest = area.height() * 0.25 - ALERT_MARGIN;
            ScrollArea::vertical()
                .id_salt(app.view.observation.round)
                .max_height(tallest)
                .min_scrolled_height(tallest)
                .show(ui, |ui| {
                    let local = app.alerts.iter().map(|alert| (alert, alert.place));
                    let by_urgency = [true, false].into_iter().flat_map(|urgent| {
                        app.log
                            .current()
                            .filter(move |entry| entry.alert.urgent == urgent)
                    });
                    let current = by_urgency.map(|entry| {
                        let alert = &entry.alert;
                        let place = match alert.place {
                            decisions::Place::Unit(_) => alert.location(&app.view, entry.at),
                            other => other,
                        };
                        (alert, place)
                    });
                    for (alert, place) in local.chain(current) {
                        let color = if alert.urgent {
                            theme::WARNING
                        } else {
                            theme::INK
                        };
                        let text = RichText::new(&alert.text).color(color).size(14.0);
                        let button = Button::new(text)
                            .fill(theme::PAPER)
                            .stroke(Stroke::new(1.0, color))
                            .wrap();
                        if ui.add(button).clicked() {
                            actions.push(Action::Visit(place));
                        }
                    }
                });
        });
}
