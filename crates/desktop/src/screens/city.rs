use eframe::egui::{Align, Button, Layout, ProgressBar, Ui};
use sim::{CityView, ProductKind, Purchase, Quantity, Refusal, Yield};

use super::{choices, mood, network, overview, parts};
use crate::app::{Action, App, Topic};
use crate::changes::{self, Figure, YIELDS, output_of};
use crate::citizens::Change;
use crate::desk::View;
use crate::{symbols, theme, wording};

pub(super) fn show(app: &App, ui: &mut Ui, actions: &mut Vec<Action>) {
    let Some(city) = app.selected_city() else {
        return;
    };
    ui.horizontal(|ui| {
        parts::icon(ui, symbols::CITY, 12.0, theme::OWN);
        ui.label(theme::heading(&city.name));
        ui.label(wording::citizens(city.population));
    });
    yields(app, ui, city, actions);
    growth(ui, city);
    mood::city(app, ui, city, actions);
    closed(ui, city);
    network::city(app, ui, city);
    if app.show_connections {
        overview::hex(app, ui);
    }
    ui.separator();
    production(app, ui, city, actions);
    ui.separator();
    land(app, ui, city, actions);
}

fn yields(app: &App, ui: &mut Ui, city: &CityView, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        ui.spacing_mut().button_padding.x = 5.0;
        for kind in YIELDS {
            parts::icon(ui, symbols::of_yield(kind), 7.0, theme::INK);
            let amount = wording::amount(output_of(&city.output, kind));
            let open = app.explained == Some(Topic::Yield(kind));
            let button = ui.add(Button::selectable(open, amount));
            let name = format!("City {}", wording::yield_name(kind));
            if parts::named(button, &name).clicked() {
                actions.push(Action::Explain(Topic::Yield(kind)));
            }
        }
    });
    if let Some(Topic::Yield(kind)) = app.explained {
        ui.label(theme::strong(wording::capitalized(wording::yield_name(
            kind,
        ))));
        let total = output_of(&city.output, kind);
        parts::ledger(ui, &city.sources, kind, total);
        if kind == Yield::Food {
            let eaten = city.food_eaten();
            let (faster, slowed) = city.growth_changes();
            let nothing = Quantity::default();
            let changes = [
                ("Eaten by citizens", nothing - eaten),
                ("Faster growth", faster),
                ("Unhappiness", nothing - slowed),
            ];
            for (what, change) in changes.into_iter().filter(|it| it.1 != nothing) {
                parts::row(ui, what, wording::signed(change));
            }
            parts::row(
                ui,
                theme::strong("Surplus"),
                theme::strong(wording::signed(city.food_surplus)),
            );
        }
    }
}

fn progress(ui: &mut Ui, stored: Quantity, goal: Quantity, text: String) {
    ui.label(text);
    ui.add(
        ProgressBar::new(wording::share(stored, goal))
            .desired_height(7.0)
            .fill(theme::OWN),
    );
}

fn growth_time(city: &CityView, lead: &str) -> String {
    match city.turns_to_grow() {
        Some(turns) => format!("{lead}{}", wording::turns(turns)),
        None if city.food_surplus < Quantity::default() => "losing food".into(),
        None => "not growing".into(),
    }
}

fn work_time(view: &View, city: &CityView, id: &str, lead: &str) -> String {
    match view.book.turns_to_finish(city, id) {
        Some(turns) => format!("{lead}{}", wording::turns(turns)),
        None => match view.book.obstacle(city, id) {
            Some(Refusal::TooSmall) => "waiting for four citizens".into(),
            Some(Refusal::NoResource(resource)) => {
                format!("waiting for {}", wording::name(resource.id()))
            }
            _ => "stalled".into(),
        },
    }
}

fn growth(ui: &mut Ui, city: &CityView) {
    let when = growth_time(city, "grows in ");
    let stored = wording::amount(city.food_stored);
    let goal = wording::amount(city.food_to_grow);
    let text = format!("{stored} of {goal} food, {when}");
    progress(ui, city.food_stored, city.food_to_grow, text);
}

fn closed(ui: &mut Ui, city: &CityView) {
    if !city.closed.is_empty() {
        let names: Vec<_> = city.closed.iter().map(|id| wording::title(id)).collect();
        let text = format!("Closed for lack of gold: {}", names.join(", "));
        ui.label(theme::warning(text));
    }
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
            if index == 0 {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    investment(app, ui, city, id, actions);
                });
            }
        });
    }
    ui.add_space(4.0);
    choices::show(app, ui, city, actions);
}

fn current_work(view: &View, ui: &mut Ui, city: &CityView, id: &str) {
    let name = wording::title(id);
    let Some(cost) = view.book.cost_in(city, id) else {
        ui.label(format!("{name}, until you change it"));
        return;
    };
    let stored = city.progress.get(id).copied().unwrap_or_default() + city.production_overflow;
    let when = work_time(view, city, id, "done in ");
    let text = format!(
        "{name}: {} of {}, {when}",
        wording::amount(stored),
        wording::amount(cost)
    );
    progress(ui, stored, cost, text);
}

fn investment(app: &App, ui: &mut Ui, city: &CityView, id: &str, actions: &mut Vec<Action>) {
    let view = &app.view;
    if city.invested.contains_key(id) {
        ui.label(theme::quiet("gold invested"));
        return;
    }
    let purchases = view.observation.purchases(&view.book, city);
    let on_offer = |offer: &&Purchase| offer.product.id == id && offer.saves > Quantity::default();
    let Some(offer) = purchases.iter().find(on_offer) else {
        return;
    };
    let [price, saves] = [offer.price, offer.saves].map(wording::amount);
    let button = Button::new(format!("Invest {price}")).shortcut_text("G");
    let allowed = offer.refusal.is_none() && app.accepts_orders();
    let name = format!("Invest {price} gold to save {saves} production");
    let after = city.with_investment(offer);
    let [now, then] = [city, &after].map(|city| work_time(view, city, id, "done in "));
    let mut hint = format!("{name}: {then}, now {now}.");
    if let Some(refusal) = &offer.refusal {
        hint = format!("{hint} {}", wording::refusal(refusal));
    }
    let button = ui.add_enabled(allowed, button.small());
    let button = button.accessible_name(name).on_disabled_hover_text(&hint);
    if button.on_hover_text(hint).clicked() {
        actions.push(Action::InvestIn(city.city, id.to_owned()));
    }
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
    if let Some(change) = app.citizen_change() {
        let label = if change.releases {
            "Release this citizen"
        } else {
            "Work this hex"
        };
        if parts::command(ui, app.accepts_orders(), label, "W").clicked() {
            actions.push(Action::Work);
        }
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for line in consequences(&app.view, city, &change) {
                ui.label(theme::quiet(line));
            }
        });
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
    } else if !app.show_connections {
        ui.label(theme::quiet(
            "Click your land to work it, or a dashed hex to buy it.",
        ));
    }
    if !app.show_connections {
        overview::hex(app, ui);
    }
}

fn consequences(view: &View, city: &CityView, change: &Change) -> Vec<String> {
    let after = &change.after;
    let yields = yield_changes(city, after);
    let Some(moves) = &change.moves else {
        let stays = if change.releases {
            "The governor keeps the citizen here for now."
        } else {
            "Keeps the citizen here."
        };
        return vec![format!("{stays} {yields}")];
    };
    let (verb, other) = if change.releases {
        ("Sends the citizen to", moves.to)
    } else {
        ("Takes the citizen from", moves.from)
    };
    let mut effects = vec![yields];
    let mut compare = |name: &str, before: String, after: String| {
        effects.push(if before == after {
            format!("{name}: still {after}.")
        } else {
            format!("{name}: {after}, was {before}.")
        });
    };
    if after.food_surplus != city.food_surplus {
        compare("Growth", growth_time(city, ""), growth_time(after, ""));
    }
    if let Some(id) = city.queue.first()
        && !is_process(view, id)
    {
        let [now, then] = [city, after].map(|city| work_time(view, city, id, ""));
        if now != then || after.output.production != city.output.production {
            compare(&wording::title(id), now, then);
        }
    }
    vec![format!("{verb} {other}."), effects.join(" ")]
}

fn yield_changes(before: &CityView, after: &CityView) -> String {
    let changes: Vec<_> = changes::yields(before, after)
        .iter()
        .map(Figure::words)
        .collect();
    if changes.is_empty() {
        "Yields stay the same.".into()
    } else {
        format!("{}.", changes.join(", "))
    }
}
