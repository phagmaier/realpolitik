use eframe::egui::{Button, Ui};
use sim::{BALANCED_SCORE, Cause, CityView, Discontent, Happiness, Mood, Output, Quantity, Remedy};

use super::{parts, rewards};
use crate::app::{Action, App, Topic};
use crate::decisions::Place;
use crate::desk::View;
use crate::{symbols, theme, wording};

const NEEDS: [Cause; 4] = [
    Cause::Distress,
    Cause::Poverty,
    Cause::Illiteracy,
    Cause::Boredom,
];

pub(super) fn empire(app: &App, ui: &mut Ui, actions: &mut Vec<Action>) {
    let Some(happiness) = app.view.observation.happiness else {
        return;
    };
    let score = happiness.score.to_string();
    let (symbol, score) = if happiness.score < BALANCED_SCORE {
        (symbols::UNHAPPY, theme::warning(score))
    } else {
        (symbols::HAPPY, theme::strong(score))
    };
    parts::icon(ui, symbol, 8.0, theme::INK);
    let score = parts::named(ui.add(Button::new(score)), "Empire happiness");
    parts::opens_below(ui, &score, |ui| account(app, ui, happiness, actions));
}

fn account(app: &App, ui: &mut Ui, happiness: Happiness, actions: &mut Vec<Action>) {
    let view = &app.view;
    let observation = &view.observation;
    ui.label(theme::strong(format!(
        "Happiness {} of 100",
        happiness.score
    )));
    parts::row(ui, "Happy citizens", happiness.happy.to_string());
    parts::row(ui, "Unhappy citizens", happiness.unhappy.to_string());
    let discontent = observation.discontent(&view.book);
    if discontent.is_none() {
        let text = format!("Growth and settlers slow below {BALANCED_SCORE}.");
        ui.label(theme::quiet(text));
    }
    for cost in costs(discontent) {
        ui.label(theme::warning(cost));
    }
    for city in &observation.cities {
        let Some(mood) = &city.mood else {
            continue;
        };
        let label = format!("{}  {}", city.name, tally(mood));
        if ui.button(label).clicked() {
            actions.push(Action::Visit(Place::City(city.city)));
            if app.explained != Some(Topic::Mood) {
                actions.push(Action::Explain(Topic::Mood));
            }
        }
    }
    rewards::meter(view, ui);
    ui.separator();
    expectations(view, ui, happiness);
}

pub(crate) fn costs(discontent: Discontent) -> Vec<String> {
    let Discontent {
        slowdown,
        yield_loss,
    } = discontent;
    let slower = (slowdown > 0).then(|| format!("Growth and settlers {slowdown}% slower."));
    let less = (yield_loss > 0).then(|| format!("{yield_loss}% less of all yields but food."));
    slower.into_iter().chain(less).collect()
}

fn expectations(view: &View, ui: &mut Ui, happiness: Happiness) {
    let observation = &view.observation;
    let Some(census) = observation.census else {
        let first = view.book.rounds_between_censuses().unwrap_or_default();
        let text = format!("Citizens expect nothing until the census of round {first}.");
        ui.label(theme::quiet(text));
        return;
    };
    ui.label(theme::strong("Each citizen expects"));
    for need in NEEDS {
        let expected = happiness.expected.of(need).unwrap_or_default();
        let name = wording::capitalized(needed(need));
        parts::row(ui, name, wording::amount(expected));
    }
    let cities = observation.cities.len();
    let percent = |cities| view.book.percent_expected(cities).unwrap_or_default();
    ui.label(theme::quiet(format!(
        "{}% of the middle city in the census of round {}. Another city adds {}%.",
        percent(cities),
        census.round,
        percent(cities + 1) - percent(cities)
    )));
}

fn needed(need: Cause) -> &'static str {
    match need {
        Cause::Starvation => "food",
        Cause::Isolation => "a connection",
        Cause::Distress => "food and production",
        Cause::Poverty => "gold",
        Cause::Illiteracy => "science",
        Cause::Boredom => "culture",
    }
}

fn tally(mood: &Mood) -> String {
    format!("{} happy, {} unhappy", mood.happy, mood.unhappy())
}

pub(super) fn city(app: &App, ui: &mut Ui, city: &CityView, actions: &mut Vec<Action>) {
    let Some(mood) = &city.mood else {
        return;
    };
    let is_open = app.explained == Some(Topic::Mood);
    let symbol = if mood.unhappy() > mood.happy {
        symbols::UNHAPPY
    } else {
        symbols::HAPPY
    };
    ui.horizontal(|ui| {
        parts::icon(ui, symbol, 7.0, theme::INK);
        let button = ui.add(Button::selectable(is_open, tally(mood)));
        if parts::named(button, "City happiness").clicked() {
            actions.push(Action::Explain(Topic::Mood));
        }
    });
    if is_open {
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(theme::quiet(comforts(mood)));
            causes(app, ui, city, mood);
        });
    }
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        rewards::city(&app.view, ui, city);
    });
}

fn comforts(mood: &Mood) -> String {
    if mood.comforts.is_empty() {
        return "Nothing makes citizens happy here yet.".into();
    }
    let comforts = mood.comforts.iter();
    let comforts: Vec<_> = comforts
        .map(|(source, count)| format!("{count} from {}", wording::name(source)))
        .collect();
    let mut text = format!("Happy: {}.", comforts.join(", "));
    if mood.comforts.values().sum::<u32>() > mood.happy {
        text.push_str(" The rest here are unhappy.");
    }
    text
}

fn causes(app: &App, ui: &mut Ui, city: &CityView, mood: &Mood) {
    let view = &app.view;
    let remedies = view.remedies(city);
    for (&cause, count) in &mood.unhappy {
        let name = wording::capitalized(wording::cause(cause));
        let why = shortage(view, city, cause);
        ui.label(theme::strong(format!("{name} {count}: {why}")));
        let remedies = remedies.get(&cause).into_iter().flatten();
        let remedies: Vec<_> = remedies.map(|it| remedy(view, it)).collect();
        let remedies = wording::capitalized(&remedies.join(", or "));
        ui.label(theme::quiet(format!("{remedies}.")));
    }
    if let Some(ignored) = ignored_by_needs(view, city, mood) {
        ui.label(theme::quiet(format!(
            "Needs count yields before {ignored}."
        )));
    }
}

fn ignored_by_needs(view: &View, city: &CityView, mood: &Mood) -> Option<String> {
    let needs = |cause| NEEDS.contains(cause);
    if !mood.unhappy.keys().any(needs) {
        return None;
    }
    let is_poor = mood.unhappy.contains_key(&Cause::Poverty);
    let pays_upkeep = made_for_needs(view, city).gold > city.full_output.gold;
    let upkeep = (is_poor && pays_upkeep).then(|| "upkeep".to_owned());
    let loss = city.discontent.yield_loss;
    let loss = (loss > 0).then(|| format!("the {loss}% loss"));
    let ignored: Vec<_> = upkeep.into_iter().chain(loss).collect();
    (!ignored.is_empty()).then(|| ignored.join(" and "))
}

fn made_for_needs(view: &View, city: &CityView) -> Output {
    let effects = &view.observation.effects;
    view.book
        .before_upkeep(effects, city.city, city.full_output)
}

fn shortage(view: &View, city: &CityView, cause: Cause) -> String {
    let made = made_for_needs(view, city);
    let (made, needs) = match cause {
        Cause::Isolation => return "not connected to the capital".into(),
        Cause::Starvation => (made.food, city.food_eaten()),
        need => {
            let happiness = view.observation.happiness;
            let needs = happiness.and_then(|it| it.needed(need, city.population));
            let made = made.answering(need);
            (made.unwrap_or_default(), needs.unwrap_or_default())
        }
    };
    let [made, needs] = [made.max(Quantity::default()), needs].map(wording::amount);
    format!("{made} of {needs} {}", needed(cause))
}

fn remedy(view: &View, remedy: &Remedy) -> String {
    match remedy {
        Remedy::Connect => {
            let capital = &view.observation.cities[0].name;
            format!("connect it to {capital}")
        }
        Remedy::Build(building) => format!("build {}", wording::title(building)),
        Remedy::Work(at) => format!("work {at}"),
        Remedy::Learn {
            technology,
            building,
        } => format!(
            "research {} for {}",
            wording::title(technology),
            wording::title(building)
        ),
        Remedy::FindLuxury => "make up for it with another kind of luxury".into(),
    }
}
