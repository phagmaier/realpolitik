use sim::{CityView, Mood, Output, ProductKind, Prospect, Quantity, UnitKind, Yield};

use crate::desk::View;
use crate::symbols::{self, Symbol};
use crate::wording;

pub(crate) const YIELDS: [Yield; 5] = [
    Yield::Food,
    Yield::Production,
    Yield::Gold,
    Yield::Science,
    Yield::Culture,
];

pub(crate) struct Figure {
    pub(crate) amount: String,
    pub(crate) symbol: Symbol,
    pub(crate) name: String,
}

impl Figure {
    pub(crate) fn words(&self) -> String {
        format!("{} {}", self.amount, self.name)
    }
}

pub(crate) fn output_of(output: &Output, kind: Yield) -> Quantity {
    match kind {
        Yield::Food => output.food,
        Yield::Production => output.production,
        Yield::Gold => output.gold,
        Yield::Science => output.science,
        Yield::Culture => output.culture,
    }
}

fn left_over(city: &CityView, kind: Yield) -> Quantity {
    match kind {
        Yield::Food => city.food_surplus,
        _ => output_of(&city.output, kind),
    }
}

fn figure(kind: Yield, amount: Quantity) -> Figure {
    Figure {
        amount: wording::signed(amount),
        symbol: symbols::of_yield(kind),
        name: wording::yield_name(kind).into(),
    }
}

pub(crate) fn left_over_in(city: &CityView) -> Vec<Figure> {
    let amounts = YIELDS.map(|kind| (kind, left_over(city, kind)));
    let matters = |&(kind, amount): &_| kind == Yield::Food || amount != Quantity::default();
    let amounts = amounts.into_iter().filter(matters);
    amounts.map(|(kind, amount)| figure(kind, amount)).collect()
}

pub(crate) fn yields(before: &CityView, after: &CityView) -> Vec<Figure> {
    yields_less(Quantity::default(), before, after)
}

fn yields_less(upkeep: Quantity, before: &CityView, after: &CityView) -> Vec<Figure> {
    let yields = YIELDS.into_iter().map(|kind| {
        let change = left_over(after, kind) - left_over(before, kind);
        match kind {
            Yield::Gold => (kind, change - upkeep),
            _ => (kind, change),
        }
    });
    yields
        .filter(|&(_, change)| change != Quantity::default())
        .map(|(kind, change)| figure(kind, change))
        .chain(moods(before, after))
        .collect()
}

fn moods(before: &CityView, after: &CityView) -> impl Iterator<Item = Figure> {
    let tally = |city: &CityView| city.mood.as_ref().map(Mood::tally).unwrap_or_default();
    let (before, after) = (tally(before), tally(after));
    let changes = [
        (before.happy, after.happy, symbols::HAPPY, "happy"),
        (before.unhappy, after.unhappy, symbols::UNHAPPY, "unhappy"),
    ];
    let changes = changes
        .into_iter()
        .filter(|(before, after, ..)| before != after);
    changes.map(|(before, after, symbol, name)| {
        let sign = if after > before { "+" } else { "−" };
        Figure {
            amount: format!("{sign}{}", before.abs_diff(after)),
            symbol,
            name: name.into(),
        }
    })
}

pub(crate) fn upkeep_of_units(view: &View, more: usize) -> Quantity {
    let units = view.observation.map.units.len();
    let cost = |units| view.book.upkeep(units, 0).units;
    cost(units + more) - cost(units)
}

pub(crate) fn promised(view: &View, product: ProductKind, prospect: &Prospect) -> Vec<Figure> {
    let book = &view.book;
    let Prospect {
        without,
        with,
        free_workers,
    } = prospect;
    let lost = without.population.saturating_sub(with.population);
    let citizens = (lost > 0).then(|| Figure {
        amount: format!("−{lost}"),
        symbol: symbols::CITIZEN,
        name: "citizen".into(),
    });
    let workers = (*free_workers > 0).then(|| Figure {
        amount: format!("+{free_workers}"),
        symbol: symbols::of_unit(UnitKind::Worker),
        name: "free worker".into(),
    });
    let reserved = with.resources.iter().filter_map(|(&resource, after)| {
        let spare = without.resources.get(&resource)?.spare;
        let taken = spare.checked_sub(after.spare).filter(|&taken| taken > 0)?;
        Some(Figure {
            amount: format!("−{taken}"),
            symbol: symbols::of_resource(book, resource),
            name: wording::name(resource.id()),
        })
    });
    let mut figures: Vec<_> = citizens.into_iter().chain(reserved).collect();
    let units = match product {
        ProductKind::Unit(_) => 1,
        _ => *free_workers as usize,
    };
    figures.extend(yields_less(upkeep_of_units(view, units), without, with));
    figures.extend(workers);
    figures
}
