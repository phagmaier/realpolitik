use sim::{CityView, Hex, Quantity};

use crate::desk::View;
use crate::symbols::{self, Symbol};
use crate::{network, wording};

pub(crate) struct Banner {
    pub(crate) at: Hex,
    pub(crate) name: String,
    pub(crate) facts: Facts,
}

pub(crate) enum Facts {
    Own(Details),
    Foreign { owner: String },
}

pub(crate) struct Details {
    pub(crate) citizens: String,
    pub(crate) mark: Mark,
    pub(crate) work: Work,
}

pub(crate) enum Mark {
    Growth { turns: String, grown: f32 },
    Connection(Option<Symbol>),
}

pub(crate) enum Work {
    Nothing,
    Underway { name: String, turns: Option<String> },
}

pub(crate) fn all(view: &View, show_connections: bool) -> impl Iterator<Item = Banner> {
    let own = view.observation.cities.iter().map(move |city| Banner {
        at: city.at,
        name: city.name.clone(),
        facts: Facts::Own(if show_connections {
            connection(view, city)
        } else {
            details(view, city)
        }),
    });
    let seen = view.observation.map.tiles.iter();
    let foreign = seen.filter_map(|(&at, seen)| {
        let owner = seen.foreign_owner?;
        let owner = if view.is_city_state(owner) {
            "City-state"
        } else {
            view.name_of(owner)
        };
        let owner = owner.to_owned();
        Some(Banner {
            at,
            name: seen.foreign_city.clone()?,
            facts: Facts::Foreign { owner },
        })
    });
    own.chain(foreign)
}

fn details(view: &View, city: &CityView) -> Details {
    let turns = match city.turns_to_grow() {
        Some(turns) => turns.to_string(),
        None if city.food_surplus < Quantity::default() => "!".into(),
        None => "–".into(),
    };
    Details {
        citizens: city.population.to_string(),
        mark: Mark::Growth {
            turns,
            grown: wording::share(city.food_stored, city.food_to_grow),
        },
        work: work(view, city),
    }
}

fn connection(view: &View, city: &CityView) -> Details {
    let mark = if city.connection.is_isolated() {
        Some(symbols::BROKEN)
    } else {
        city.connection.pays().then_some(symbols::LINKED)
    };
    Details {
        citizens: city.population.to_string(),
        mark: Mark::Connection(mark),
        work: Work::Underway {
            name: wording::capitalized(network::state(view, city)),
            turns: None,
        },
    }
}

fn work(view: &View, city: &CityView) -> Work {
    let Some(id) = city.queue.first() else {
        return Work::Nothing;
    };
    let name = wording::title(id);
    let has_an_end = view.book.product(id).is_some_and(|it| it.cost.is_some());
    let turns = view.book.turns_to_finish(city, id);
    let name = if has_an_end && turns.is_none() {
        format!("{name} waits")
    } else {
        name
    };
    Work::Underway {
        name,
        turns: turns.map(|turns| turns.to_string()),
    }
}
