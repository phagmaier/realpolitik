use session::{News, Notice};
use sim::Hex;

use crate::decisions::Place;
use crate::desk::View;
use crate::screens::mood::costs;
use crate::screens::rewards::what_an_age_does;
use crate::wording;

#[derive(Default)]
pub(crate) struct Log {
    pub(crate) entries: Vec<Entry>,
    pub(crate) page: u32,
    live: usize,
}

pub(crate) struct Entry {
    pub(crate) round: u32,
    pub(crate) opening: bool,
    pub(crate) at: Hex,
    pub(crate) alert: Alert,
}

impl Log {
    pub(crate) fn add(&mut self, view: &View, notices: &[Notice]) {
        self.entries.extend(notices.iter().map(|notice| Entry {
            round: notice.round,
            opening: matches!(notice.kind, News::Turn),
            at: notice.at,
            alert: Alert::describe(view, notice),
        }));
    }

    pub(crate) fn quiet(&mut self) {
        self.live = self.entries.len();
    }

    pub(crate) fn current(&self) -> impl Iterator<Item = &Entry> {
        self.entries[self.live..]
            .iter()
            .filter(|entry| !entry.opening)
    }
}

pub(crate) struct Alert {
    pub(crate) text: String,
    pub(crate) place: Place,
    pub(crate) urgent: bool,
}

impl Alert {
    pub(crate) fn note(text: String, place: Place) -> Self {
        Self {
            text,
            place,
            urgent: false,
        }
    }

    pub(crate) fn urgent(text: String, place: Place) -> Self {
        Self {
            text,
            place,
            urgent: true,
        }
    }

    pub(crate) fn describe(view: &View, notice: &Notice) -> Self {
        let here = Place::Hex(notice.at);
        let name = |city| view.city(city).map_or("City", |city| city.name.as_str());
        match &notice.kind {
            News::Turn => Self::note(format!("Round {} began", notice.round), here),
            News::Founded(city) => {
                Self::note(format!("Founded {}", name(*city)), Place::City(*city))
            }
            News::Bought { city, cost } => Self::note(
                format!(
                    "{} bought land for {} gold",
                    name(*city),
                    wording::amount(*cost)
                ),
                here,
            ),
            News::Hired { city, kind, cost } => Self::note(
                format!(
                    "{} bought a {} for {} gold",
                    name(*city),
                    wording::unit(*kind).to_lowercase(),
                    wording::amount(*cost)
                ),
                here,
            ),
            News::Invested {
                city,
                building,
                cost,
            } => Self::note(
                format!(
                    "{} invested {} gold in {}",
                    name(*city),
                    wording::amount(*cost),
                    wording::title(building)
                ),
                Place::City(*city),
            ),
            News::Closed { city, building } => Self::urgent(
                format!(
                    "Too little gold: {} in {} closed",
                    wording::title(building),
                    name(*city)
                ),
                Place::City(*city),
            ),
            News::Reopened { city, building } => Self::note(
                format!("{} in {} reopened", wording::title(building), name(*city)),
                Place::City(*city),
            ),
            News::Disbanded { kind, .. } => Self::urgent(
                format!(
                    "Too little gold: a {} left",
                    wording::unit(*kind).to_lowercase()
                ),
                here,
            ),
            News::Mood(score) => {
                let costs = costs(view.book.discontent(*score));
                let cities = &view.observation.cities;
                let capital = cities.iter().find(|city| city.at == notice.at);
                let place = capital.map_or(here, |city| Place::City(city.city));
                if costs.is_empty() {
                    let text = format!("Happiness is {score}: growth is back to full speed");
                    Self::note(text, place)
                } else {
                    let costs = costs.join(" ");
                    Self::urgent(format!("Happiness is {score}. {costs}"), place)
                }
            }
            News::Grew { city, population } => Self::note(
                format!("{} grew to {}", name(*city), wording::citizens(*population)),
                Place::City(*city),
            ),
            News::Starved { city, population } => Self::urgent(
                format!(
                    "{} starved to {}",
                    name(*city),
                    wording::citizens(*population)
                ),
                Place::City(*city),
            ),
            News::Completed { city, product } => Self::note(
                format!("{} finished {}", name(*city), wording::title(product)),
                Place::City(*city),
            ),
            News::Claimed(city) => Self::note(format!("{} claimed new land", name(*city)), here),
            News::LostProduction {
                city,
                lost,
                blocked,
            } => {
                let reason = match blocked {
                    Some(blocked) => {
                        let product = wording::title(&blocked.product);
                        format!("{product} {}", wording::holds_up(&blocked.reason))
                    }
                    None => "nothing was queued".into(),
                };
                let lost = wording::amount(*lost);
                Self::urgent(
                    format!("{} lost {lost} production: {reason}", name(*city)),
                    Place::City(*city),
                )
            }
            News::Discovered(id) => {
                let mut text = format!("Discovered {}", wording::title(id));
                let gives = wording::unlocks(&view.book, id);
                if !gives.is_empty() {
                    text.push_str(". Unlocked ");
                    text.push_str(&gives);
                }
                Self::note(text, Place::Research)
            }
            News::Ready { unit, kind } => Self::note(
                format!("{} ready for orders", wording::unit(*kind)),
                Place::Unit(*unit),
            ),
            News::Improved(improvement) => Self::note(
                format!("{} finished", wording::title(improvement.id())),
                here,
            ),
            News::CutOff { city, closed_by } => {
                let mut text = format!("{} is cut off from the capital", name(*city));
                if let Some(owner) = closed_by {
                    let owner = view.name_of(*owner);
                    text.push_str(&format!(": no passage through {owner}"));
                }
                Self::urgent(text, Place::City(*city))
            }
            News::Connected(city) => Self::note(
                format!("{} is connected to the capital", name(*city)),
                Place::City(*city),
            ),
            News::NoRoom(kind) => Self::urgent(
                format!(
                    "No room for a new {}. Clear a hex.",
                    wording::unit(*kind).to_lowercase()
                ),
                here,
            ),
            News::Halted { unit, kind, reason } => Self::urgent(
                format!(
                    "{} stopped. {}",
                    wording::unit(*kind),
                    wording::refusal(reason)
                ),
                Place::Unit(*unit),
            ),
            News::Met { owner, unit } => {
                let mut text = format!("Met {}", view.name_of(*owner));
                if view.is_city_state(*owner) {
                    text.push_str(", a city-state");
                }
                if let Some(kind) = unit {
                    text.push_str(&format!(": {}", wording::unit(*kind).to_lowercase()));
                }
                Self::note(text, here)
            }
            News::FoundCity { owner, name } if view.is_city_state(*owner) => {
                Self::note(format!("Found the city of {name}"), here)
            }
            News::FoundCity { owner, name } => Self::note(
                format!("Found {name}, a city of {}", view.name_of(*owner)),
                here,
            ),
            News::GoldenAge { turns } => {
                let turns = wording::turns(*turns);
                let effects = what_an_age_does(view);
                Self::note(format!("Golden age for {turns}: {effects}"), here)
            }
            News::GoldenAgeEnded => Self::note("The golden age is over".into(), here),
            News::AsksFor { city, luxury } => {
                let luxury = wording::title(luxury.id());
                Self::note(
                    format!("{} asks for {luxury}", name(*city)),
                    Place::City(*city),
                )
            }
            News::Celebrates {
                city,
                luxury,
                turns,
            } => {
                let luxury = wording::title(luxury.id());
                let turns = wording::turns(*turns);
                Self::note(
                    format!(
                        "{} celebrates {luxury}: faster growth for {turns}",
                        name(*city)
                    ),
                    Place::City(*city),
                )
            }
            News::SearchedRuins(id) => {
                let effects = view.book.effects(id).iter();
                let gifts: Vec<_> = effects.map(|it| wording::effect(it, false)).collect();
                let find = wording::title(id);
                Self::note(format!("{find} in the ruins: {}", gifts.join(", ")), here)
            }
            News::SawWonder(wonder) => {
                let name = wording::place(wonder.id());
                Self::note(format!("Found {name}, a natural wonder"), here)
            }
            News::Sighted { owner, kind } => Self::note(
                format!(
                    "Sighted a {} of {}",
                    wording::unit(*kind).to_lowercase(),
                    view.name_of(*owner)
                ),
                here,
            ),
        }
    }

    pub(crate) fn location(&self, view: &View, at: Hex) -> Place {
        match self.place {
            Place::City(id) if view.city(id).is_some_and(|city| city.at == at) => self.place,
            Place::Unit(id) if view.unit(id).is_some_and(|unit| unit.at == at) => self.place,
            _ => Place::Hex(at),
        }
    }
}
