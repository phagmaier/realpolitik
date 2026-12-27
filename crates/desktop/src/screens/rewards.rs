use eframe::egui::Ui;
use sim::{CityView, GoldenAge, Observation, Resource};

use super::parts;
use crate::desk::View;
use crate::{symbols, theme, wording};

pub(super) fn age_under_way(view: &View, ui: &mut Ui) {
    let age = view.observation.golden_age;
    if let Some(age) = age.filter(|age| age.turns_left > 0) {
        let left = wording::turns(age.turns_left);
        parts::icon(ui, symbols::GOLDEN_AGE, 8.0, theme::INK);
        let turns = ui.label(theme::strong(age.turns_left.to_string()));
        parts::named(turns, &format!("Golden age: {left} left"));
    }
}

pub(super) fn meter(view: &View, ui: &mut Ui) {
    let Some(age) = view.observation.golden_age else {
        return;
    };
    ui.separator();
    if age.turns_left > 0 {
        let left = wording::turns(age.turns_left);
        ui.label(theme::strong(format!("Golden age: {left} left")));
        ui.label(theme::quiet(format!("{}.", what_an_age_does(view))));
    }
    parts::row(
        ui,
        theme::strong("Next golden age"),
        format!("{} of {}", age.points, age.cost),
    );
    parts::row(ui, "Each turn", format!("+{}", age.each_turn));
    ui.label(theme::quiet(outlook(view, age)));
}

fn outlook(view: &View, age: GoldenAge) -> String {
    let Some(turns) = age.turns_to_next() else {
        return "It fills while more citizens are happy than unhappy.".into();
    };
    let percent = view.book.percent_per_city_for_a_golden_age();
    let dearer = percent.filter(|&percent| percent > 0);
    let dearer = dearer.map(|percent| format!(" Every further city adds {percent}% to the cost."));
    let what = match age.turns_left {
        0 => format!(", then {}", what_an_age_brings(view)),
        _ => String::new(),
    };
    let when = wording::turns(turns);
    format!("In {when}{what}.{}", dearer.unwrap_or_default())
}

pub(crate) fn what_an_age_does(view: &View) -> String {
    let id = view.book.golden_age_id().unwrap_or_default();
    let effects = view.book.effects(id).iter();
    let effects: Vec<_> = effects.map(|it| wording::effect(it, false)).collect();
    effects.join(", ")
}

fn what_an_age_brings(view: &View) -> String {
    let rounds = view.book.rounds_in_a_golden_age().unwrap_or_default();
    let effects = what_an_age_does(view);
    format!("{} of {effects}", wording::turns(rounds))
}

pub(super) fn supplies(city: &CityView, luxury: Resource) -> bool {
    let stock = city.resources.get(&luxury);
    stock.is_some_and(|stock| stock.supply > 0)
}

pub(super) fn city(view: &View, ui: &mut Ui, city: &CityView) {
    let seen = &view.observation;
    let book = &view.book;
    let percent = book.percent_faster_in_a_celebration(&seen.effects, city);
    let growth = |turns| format!("{percent}% faster growth for {}", wording::turns(turns));
    if let Some(party) = city.celebration {
        let luxury = wording::title(party.luxury.id());
        ui.label(format!("Celebrates {luxury}"));
        let left = party.turns_left(seen.round);
        ui.label(theme::quiet(format!("{}.", growth(left))));
    }
    let Some(wish) = city.wish else {
        return;
    };
    let luxury = wording::title(wish.luxury.id());
    ui.label(format!("Asks for {luxury} until round {}", wish.until));
    let rounds = book.rounds_in_a_celebration().unwrap_or_default();
    let reward = format!("It would bring {}.", growth(rounds));
    ui.label(theme::quiet(reward));
    let mut others = seen.cities.iter();
    let has_it = others.find(|other| supplies(other, wish.luxury));
    if let Some(other) = has_it.filter(|_| !supplies(city, wish.luxury)) {
        let text = format!(
            "{} has it. Connecting them would bring it here.",
            other.name
        );
        ui.label(theme::quiet(text));
    }
}

pub(super) fn who_asks_for(seen: &Observation, luxury: Resource) -> Option<String> {
    let cities = seen.cities.iter();
    let asking = cities.filter(|city| city.wish.is_some_and(|wish| wish.luxury == luxury));
    let asking: Vec<_> = asking.map(|city| city.name.as_str()).collect();
    match asking[..] {
        [] => None,
        [city] => Some(format!("{city} asks for it")),
        [city, other] => Some(format!("{city} and {other} ask for it")),
        [city, ..] => Some(format!("{city} and {} others ask for it", asking.len() - 1)),
    }
}
