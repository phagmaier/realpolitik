use eframe::egui::{Button, ProgressBar, Ui};
use sim::{CityView, Output, Product, ProductKind, Quantity, Refusal, Resource};

use super::{overview, parts};
use crate::app::{Action, App};
use crate::desk::View;
use crate::{symbols, theme, wording};

const RESOURCES: [Resource; 5] = [
    Resource::Food,
    Resource::Production,
    Resource::Gold,
    Resource::Science,
    Resource::Culture,
];

pub(super) fn show(app: &App, ui: &mut Ui, actions: &mut Vec<Action>) {
    let Some(city) = app.selected_city() else {
        return;
    };
    ui.horizontal(|ui| {
        parts::icon(ui, symbols::CITY, 12.0, theme::OWN);
        ui.label(theme::heading(wording::city(city.city)));
        ui.label(wording::citizens(city.population));
    });
    yields(app, ui, city, actions);
    growth(ui, city);
    ui.separator();
    production(app, ui, city, actions);
    ui.separator();
    land(app, ui, city, actions);
}

fn yields(app: &App, ui: &mut Ui, city: &CityView, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        for resource in RESOURCES {
            parts::icon(ui, symbols::of_resource(resource), 7.0, theme::INK);
            let amount = wording::amount(parts::output_of(&city.output, resource));
            let open = app.explained == Some(resource);
            let button = ui.add(Button::selectable(open, amount));
            let name = format!("City {}", wording::resource(resource));
            if parts::named(button, &name).clicked() {
                actions.push(Action::Explain(resource));
            }
        }
    });
    if let Some(resource) = app.explained {
        ui.label(theme::strong(wording::capitalized(wording::resource(
            resource,
        ))));
        let total = parts::output_of(&city.output, resource);
        parts::ledger(ui, &city.sources, resource, total);
        if resource == Resource::Food {
            let eaten = city.output.food - city.food_surplus;
            parts::row(
                ui,
                "Eaten by citizens",
                format!("−{}", wording::amount(eaten)),
            );
            parts::row(
                ui,
                theme::strong("Surplus"),
                theme::strong(wording::signed(city.food_surplus)),
            );
        }
    }
}

fn progress(ui: &mut Ui, stored: Quantity, goal: Quantity, text: String) {
    let share = stored.hundredths() as f32 / goal.hundredths().max(1) as f32;
    ui.label(text);
    ui.add(
        ProgressBar::new(share.clamp(0.0, 1.0))
            .desired_height(7.0)
            .fill(theme::OWN),
    );
}

fn growth(ui: &mut Ui, city: &CityView) {
    let when = match city.turns_to_grow() {
        Some(turns) => format!("grows in {}", wording::turns(turns)),
        None if city.food_surplus < Quantity::default() => "losing food".into(),
        None => "not growing".into(),
    };
    let stored = wording::amount(city.food_stored);
    let goal = wording::amount(city.food_to_grow);
    let text = format!("{stored} of {goal} food, {when}");
    progress(ui, city.food_stored, city.food_to_grow, text);
}

pub(crate) fn options<'a>(
    view: &'a View,
    city: &'a CityView,
) -> Vec<(Product<'a>, Option<Refusal>)> {
    let mut options: Vec<_> = view
        .book
        .offers(city, &view.observation.effects)
        .filter(|(_, refusal)| !matches!(refusal, Some(Refusal::AlreadyBuilt(_))))
        .filter(|(product, _)| {
            product.kind != ProductKind::Building || !city.queue.iter().any(|id| id == product.id)
        })
        .collect();
    options.sort_by_key(|(product, refusal)| {
        let kind = match product.kind {
            ProductKind::Unit(_) => 0,
            ProductKind::Building => 1,
            ProductKind::Process => 2,
        };
        (refusal.is_some(), kind, product.cost, product.id)
    });
    options
}

fn is_process(view: &View, id: &str) -> bool {
    view.book
        .product(id)
        .is_some_and(|product| product.kind == ProductKind::Process)
}

pub(crate) fn queue_with(view: &View, city: &CityView, id: &str) -> Vec<String> {
    let mut queue = city.queue.clone();
    let trailing = queue.last().is_some_and(|last| is_process(view, last));
    if trailing && is_process(view, id) {
        queue.pop();
    }
    let before_process = trailing && !is_process(view, id);
    queue.insert(queue.len() - usize::from(before_process), id.to_owned());
    queue
}

fn production(app: &App, ui: &mut Ui, city: &CityView, actions: &mut Vec<Action>) {
    let view = &app.view;
    match city.queue.first() {
        None => {
            ui.label(theme::warning("Nothing is being made"));
        }
        Some(id) => current_work(view, ui, city, id),
    }
    for (index, id) in city.queue.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = 18.0;
            let name = wording::title(id);
            let remove = Button::new("Remove").small();
            let remove = ui.add_enabled(app.accepts_orders(), remove);
            if remove.accessible_name(format!("Remove {name}")).clicked() {
                actions.push(Action::Unqueue(index, id.clone()));
            }
            if index > 0 && !is_process(view, id) {
                let first = Button::new("First").small();
                let first = ui.add_enabled(app.accepts_orders(), first);
                if first
                    .accessible_name(format!("Make {name} first"))
                    .clicked()
                {
                    actions.push(Action::Hurry(index, id.clone()));
                }
            }
            ui.label(format!("{}. {name}", index + 1));
        });
    }
    ui.add_space(4.0);
    ui.label(theme::strong("Add to the queue"));
    let mut locked = Vec::new();
    for (index, (product, refusal)) in options(view, city).into_iter().enumerate() {
        let name = wording::title(product.id);
        let converts = product.kind == ProductKind::Process;
        let effects = view.book.effects(product.id).iter();
        let effects: Vec<_> = effects
            .map(|effect| wording::effect(effect, converts))
            .collect();
        if let Some(Refusal::Locked(technology)) = &refusal {
            locked.push(format!("{name} ({})", wording::title(technology)));
            continue;
        }
        if let Some(refusal) = refusal {
            ui.label(theme::quiet(format!(
                "{name}: {}",
                wording::refusal(&refusal)
            )))
            .on_hover_text(effects.join("\n"));
            continue;
        }
        let time = match product.cost {
            Some(_) => wording::estimate(view.book.turns_to_finish(city, product.id)),
            None => "ongoing".into(),
        };
        let key = if index < 9 {
            (index + 1).to_string()
        } else {
            String::new()
        };
        let label = format!("{name}, {time}");
        let button = parts::command(ui, app.accepts_orders(), &label, &key);
        let button = button.accessible_name(format!("Add {name}"));
        let cost = product
            .cost
            .map(|cost| format!("Costs {} production", wording::amount(cost)));
        let details: Vec<_> = cost.into_iter().chain(effects).collect();
        if button.on_hover_text(details.join("\n")).clicked() {
            actions.push(Action::Enqueue(product.id.to_owned()));
        }
    }
    if !locked.is_empty() {
        let text = format!("Research first: {}.", locked.join(", "));
        ui.label(theme::quiet(text));
    }
}

fn current_work(view: &View, ui: &mut Ui, city: &CityView, id: &str) {
    let name = wording::title(id);
    let Some(cost) = view.book.product(id).and_then(|product| product.cost) else {
        ui.label(format!("{name}, until you change it"));
        return;
    };
    let stored = city.progress.get(id).copied().unwrap_or_default() + city.production_overflow;
    let when = match view.book.turns_to_finish(city, id) {
        Some(turns) => format!("done in {}", wording::turns(turns)),
        None if city.output.production > Quantity::default() => "waiting for four citizens".into(),
        None => "stalled".into(),
    };
    let text = format!(
        "{name}: {} of {}, {when}",
        wording::amount(stored),
        wording::amount(cost)
    );
    progress(ui, stored, cost, text);
}

fn land(app: &App, ui: &mut Ui, city: &CityView, actions: &mut Vec<Action>) {
    let observation = &app.view.observation;
    let when = match observation.turns_to_claim(city) {
        Some(turns) => format!("new land in {}", wording::turns(turns)),
        None if observation.claimable(city).next().is_none() => "no land left to claim".into(),
        None => "no new land".into(),
    };
    ui.label(format!(
        "{} of {} culture, {when}",
        wording::amount(city.culture_stored),
        wording::amount(city.claim_cost)
    ));
    let tile = app.cursor;
    if let Ok(ledger) = observation.preview_lock(&app.view.book, city, tile) {
        if parts::command(ui, app.accepts_orders(), "Work this hex", "W").clicked() {
            actions.push(Action::Work);
        }
        ui.label(theme::quiet(change(&city.output, &ledger.total)));
    } else if city.locked_tiles.contains(&tile) {
        ui.label(theme::quiet("A citizen always works this hex."));
    } else if observation.claimable(city).any(|at| at == tile) {
        let price = observation.preview_purchase(city, tile);
        let cost = wording::amount(city.purchase_cost);
        let label = format!("Buy this hex for {cost} gold");
        let allowed = price.is_ok() && app.accepts_orders();
        if parts::command(ui, allowed, &label, "B").clicked() {
            actions.push(Action::Buy);
        }
        if let Err(refusal) = price {
            ui.label(theme::quiet(wording::refusal(&refusal)));
        }
    } else {
        ui.label(theme::quiet(
            "Click your land to work it, or a dashed hex to buy it.",
        ));
    }
    overview::hex(app, ui);
}

fn change(before: &Output, after: &Output) -> String {
    let changes: Vec<_> = RESOURCES
        .into_iter()
        .map(|resource| {
            let old = parts::output_of(before, resource);
            (resource, parts::output_of(after, resource) - old)
        })
        .filter(|&(_, difference)| difference != Quantity::default())
        .map(|(resource, difference)| {
            format!(
                "{} {}",
                wording::signed(difference),
                wording::resource(resource)
            )
        })
        .collect();
    if changes.is_empty() {
        "Keeps a citizen here. Yields stay the same.".into()
    } else {
        format!("Changes the city by {}.", changes.join(", "))
    }
}
