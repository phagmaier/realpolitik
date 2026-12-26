use sim::{CityView, Hex, Quantity};

use crate::desk::View;
use crate::wording;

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
    pub(crate) growth: String,
    pub(crate) grown: f32,
    pub(crate) work: Work,
}

pub(crate) enum Work {
    Nothing,
    Underway { name: String, turns: Option<String> },
}

pub(crate) fn all(view: &View) -> impl Iterator<Item = Banner> {
    let own = view.observation.cities.iter().map(|city| Banner {
        at: city.at,
        name: city.name.clone(),
        facts: Facts::Own(details(view, city)),
    });
    let seen = view.observation.map.tiles.iter();
    let foreign = seen.filter_map(|(&at, seen)| {
        let owner = view.empire(seen.foreign_owner?).to_owned();
        Some(Banner {
            at,
            name: seen.foreign_city.clone()?,
            facts: Facts::Foreign { owner },
        })
    });
    own.chain(foreign)
}

fn details(view: &View, city: &CityView) -> Details {
    let growth = match city.turns_to_grow() {
        Some(turns) => turns.to_string(),
        None if city.food_surplus < Quantity::default() => "!".into(),
        None => "–".into(),
    };
    Details {
        citizens: city.population.to_string(),
        growth,
        grown: wording::share(city.food_stored, city.food_to_grow),
        work: work(view, city),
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
