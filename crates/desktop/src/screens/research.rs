use std::collections::BTreeMap;

use eframe::egui::epaint::CubicBezierShape;
use eframe::egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Margin, Pos2, Rect, ScrollArea, Sense, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};
use sim::Quantity;

use super::parts;
use crate::app::{Action, App};
use crate::desk::View;
use crate::{symbols, theme, wording};

const CARD: Vec2 = vec2(172.0, 74.0);
const GAP: Vec2 = vec2(24.0, 26.0);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Standing {
    Known,
    Queued(usize),
    Open,
    Distant,
}

fn standing(view: &View, id: &str) -> Standing {
    let research = &view.observation.research;
    let known = |id: &str| research.known.iter().any(|other| other == id);
    if known(id) {
        Standing::Known
    } else if let Some(index) = research.queue.iter().position(|other| other == id) {
        Standing::Queued(index)
    } else if view.book.prerequisites(id).iter().all(|id| known(id)) {
        Standing::Open
    } else {
        Standing::Distant
    }
}

fn depth(view: &View, id: &str) -> usize {
    let parents = view.book.prerequisites(id).iter();
    parents
        .map(|parent| depth(view, parent) + 1)
        .max()
        .unwrap_or(0)
}

fn arrange(view: &View) -> BTreeMap<&str, (usize, f32)> {
    let mut columns: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
    for id in view.book.technologies() {
        columns.entry(depth(view, id)).or_default().push(id);
    }
    let tallest = columns.values().map(Vec::len).max().unwrap_or(0) as f32;
    let mut places: BTreeMap<&str, (usize, f32)> = BTreeMap::new();
    for (column, mut ids) in columns {
        let wish = |id: &str| {
            let parents = view.book.prerequisites(id);
            let rows = parents.iter().map(|parent| places[parent.as_str()].1);
            rows.sum::<f32>() / parents.len().max(1) as f32
        };
        ids.sort_by(|a, b| wish(a).total_cmp(&wish(b)).then_with(|| a.cmp(b)));
        let inset = (tallest - ids.len() as f32) / 2.0;
        for (row, id) in ids.into_iter().enumerate() {
            places.insert(id, (column, inset + row as f32));
        }
    }
    places
}

fn cost(view: &View, id: &str) -> Quantity {
    let seen = &view.observation;
    view.book
        .research_cost(id, seen.cities.len(), &seen.discoveries)
        .unwrap_or_default()
}

pub(crate) fn tree(app: &mut App, ui: &mut Ui, actions: &mut Vec<Action>) {
    let frame = Frame::new()
        .fill(theme::SHADED_PAPER)
        .inner_margin(Margin::same(14));
    frame.show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        ui.label(theme::heading("Technology"));
        ui.label(theme::quiet(
            "Choose a goal. What it needs is added first. Hold Shift to add it after the current goals.",
        ));
        ui.add_space(8.0);
        ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            let places = arrange(&app.view);
            let columns = places.values().map(|&(column, _)| column + 1).max();
            let rows = places.values().map(|&(_, row)| row + 1.0).fold(0.0, f32::max);
            let size = vec2(
                columns.unwrap_or(0) as f32 * (CARD.x + GAP.x),
                rows * (CARD.y + GAP.y),
            );
            let (area, _) = ui.allocate_exact_size(size, Sense::hover());
            let card = |id: &str| {
                let (column, row) = places[id];
                let offset = vec2(column as f32, row) * (CARD + GAP) + GAP / 2.0;
                Rect::from_min_size(area.min + offset, CARD)
            };
            for &id in places.keys() {
                for parent in app.view.book.prerequisites(id) {
                    let known = standing(&app.view, parent) == Standing::Known;
                    link(ui, card(parent).right_center(), card(id).left_center(), known);
                }
            }
            for &id in places.keys() {
                technology(app, ui, id, card(id), actions);
            }
        });
    });
}

fn link(ui: &Ui, from: Pos2, to: Pos2, known: bool) {
    let bend = (to.x - from.x) * 0.6;
    let stroke = if known {
        Stroke::new(2.5, theme::OWN)
    } else {
        Stroke::new(1.5, theme::SOFT_INK)
    };
    ui.painter().add(CubicBezierShape::from_points_stroke(
        [
            from,
            pos2(from.x + bend, from.y),
            pos2(to.x - bend, to.y),
            to,
        ],
        false,
        Color32::TRANSPARENT,
        stroke,
    ));
}

fn technology(app: &App, ui: &mut Ui, id: &str, rect: Rect, actions: &mut Vec<Action>) {
    let view = &app.view;
    let name = wording::title(id);
    let standing = standing(view, id);
    let available = standing != Standing::Known && app.accepts_orders();
    let sense = if available {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, ui.scope_id().with(id), sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, available, &name));
    let (fill, ink) = match standing {
        Standing::Known => (theme::OWN, Color32::WHITE),
        Standing::Queued(0) => (Color32::WHITE, theme::INK),
        _ => (theme::PAPER, theme::INK),
    };
    let edge = if response.has_focus() {
        Stroke::new(3.0, theme::MARKED)
    } else if response.hovered() || standing == Standing::Queued(0) {
        Stroke::new(2.0, theme::OWN)
    } else {
        Stroke::new(1.0, theme::SOFT_INK)
    };
    let painter = ui.painter();
    painter.rect(rect, CornerRadius::same(2), fill, edge, StrokeKind::Inside);
    let left = rect.min + vec2(10.0, 8.0);
    painter.text(left, Align2::LEFT_TOP, &name, theme::bold(15.0), ink);
    let status = match standing {
        Standing::Known => "Known".into(),
        Standing::Queued(0) => format!(
            "Researching: {}",
            wording::estimate(view.observation.research.turns)
        ),
        Standing::Queued(index) => format!("Number {} in line", index + 1),
        Standing::Open | Standing::Distant => {
            format!("{} science", wording::amount(cost(view, id)))
        }
    };
    let small = FontId::proportional(13.0);
    painter.text(left + vec2(0.0, 20.0), Align2::LEFT_TOP, status, small, ink);
    let gives: Vec<_> = view
        .book
        .unlocks(id)
        .map(|unlocked| match unlocked {
            sim::Unlocked::Building(id) => wording::title(id),
            sim::Unlocked::Improvement(improvement) => wording::title(improvement.id()),
        })
        .collect();
    painter.text(
        left + vec2(0.0, 38.0),
        Align2::LEFT_TOP,
        gives.join(", "),
        theme::italic(14.0),
        ink,
    );
    if standing == Standing::Known {
        let corner = rect.right_top() + vec2(-16.0, 16.0);
        symbols::draw(painter, symbols::DONE, corner, 7.0, ink);
    }
    let paid = view.observation.research.progress.get(id);
    if let Some(paid) = paid {
        let share = paid.hundredths() as f32 / cost(view, id).hundredths().max(1) as f32;
        let bar = Rect::from_min_size(
            rect.left_bottom() - vec2(0.0, 6.0),
            vec2(rect.width() * share.clamp(0.0, 1.0), 6.0),
        );
        painter.rect_filled(bar.shrink(1.0), 0.0, theme::OWN);
    }
    let needs: Vec<_> = view
        .book
        .prerequisites(id)
        .iter()
        .map(|id| wording::title(id))
        .collect();
    let mut lines = Vec::new();
    if !needs.is_empty() {
        lines.push(format!("Needs {}", needs.join(" and ")));
    }
    let effects = view.book.effects(id).iter();
    lines.extend(effects.map(|effect| wording::effect(effect, false)));
    for unlocked in view.book.unlocks(id) {
        let id = match unlocked {
            sim::Unlocked::Building(id) => id,
            sim::Unlocked::Improvement(improvement) => improvement.id(),
        };
        let effects = view.book.effects(id).iter();
        lines.extend(
            effects.map(|effect| {
                format!("{}: {}", wording::title(id), wording::effect(effect, false))
            }),
        );
    }
    if response.on_hover_text(lines.join("\n")).clicked() {
        let after = ui.input(|input| input.modifiers.shift);
        let goal = id.to_owned();
        actions.push(Action::Research { goal, after });
    }
}

pub(super) fn details(app: &App, ui: &mut Ui) {
    let view = &app.view;
    let research = &view.observation.research;
    ui.label(theme::heading("Research"));
    parts::row(ui, "Science each turn", wording::signed(research.science));
    if research.overflow != Quantity::default() {
        parts::row(ui, "Carried over", wording::amount(research.overflow));
    }
    ui.separator();
    if research.queue.is_empty() {
        ui.label(theme::warning("No goal chosen"));
        ui.label(theme::quiet(
            "Science earned without a goal is lost. Choose any technology on the left.",
        ));
    }
    for (index, id) in research.queue.iter().enumerate() {
        let paid = research.progress.get(id).copied().unwrap_or_default();
        let price = wording::amount(cost(view, id));
        let status = if paid == Quantity::default() {
            price
        } else {
            format!("{} of {price}", wording::amount(paid))
        };
        parts::row(ui, format!("{}. {}", index + 1, wording::title(id)), status);
    }
    if !research.queue.is_empty() {
        let when = match research.turns {
            Some(turns) => format!("First result in {}.", wording::turns(turns)),
            None => "Stalled: your cities make no science.".into(),
        };
        ui.label(theme::quiet(when));
    }
    ui.separator();
    ui.label(theme::strong("What changes the price"));
    let cities = view.observation.cities.len().saturating_sub(1);
    parts::row(ui, "More cities, 10% each", format!("+{}%", cities * 10));
    ui.label(theme::quiet(
        "Each known rival that has a technology lowers its price by 4%.",
    ));
}
