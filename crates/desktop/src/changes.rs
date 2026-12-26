use sim::{CityView, Output, Prospect, Quantity, Resource, UnitKind};

use crate::symbols::{self, Symbol};
use crate::wording;

pub(crate) const RESOURCES: [Resource; 5] = [
    Resource::Food,
    Resource::Production,
    Resource::Gold,
    Resource::Science,
    Resource::Culture,
];

pub(crate) struct Figure {
    pub(crate) amount: String,
    pub(crate) symbol: Symbol,
    pub(crate) name: &'static str,
}

impl Figure {
    pub(crate) fn words(&self) -> String {
        format!("{} {}", self.amount, self.name)
    }
}

pub(crate) fn output_of(output: &Output, resource: Resource) -> Quantity {
    match resource {
        Resource::Food => output.food,
        Resource::Production => output.production,
        Resource::Gold => output.gold,
        Resource::Science => output.science,
        Resource::Culture => output.culture,
    }
}

fn left_over(city: &CityView, resource: Resource) -> Quantity {
    match resource {
        Resource::Food => city.food_surplus,
        _ => output_of(&city.output, resource),
    }
}

pub(crate) fn yields(before: &CityView, after: &CityView) -> Vec<Figure> {
    let changes = RESOURCES.into_iter().map(|resource| {
        let change = left_over(after, resource) - left_over(before, resource);
        (resource, change)
    });
    changes
        .filter(|&(_, change)| change != Quantity::default())
        .map(|(resource, change)| Figure {
            amount: wording::signed(change),
            symbol: symbols::of_resource(resource),
            name: wording::resource(resource),
        })
        .collect()
}

pub(crate) fn promised(prospect: &Prospect) -> Vec<Figure> {
    let Prospect {
        without,
        with,
        free_workers,
    } = prospect;
    let lost = without.population.saturating_sub(with.population);
    let citizens = (lost > 0).then(|| Figure {
        amount: format!("−{lost}"),
        symbol: symbols::CITIZEN,
        name: "citizen",
    });
    let workers = (*free_workers > 0).then(|| Figure {
        amount: format!("+{free_workers}"),
        symbol: symbols::of_unit(UnitKind::Worker),
        name: "free worker",
    });
    let mut figures: Vec<_> = citizens.into_iter().collect();
    figures.extend(yields(without, with));
    figures.extend(workers);
    figures
}
