use std::cmp::Reverse;
use std::collections::BTreeMap;

use serde::Serialize;

use crate::{
    Cause, CityView, Hex, Mood, Observation, Product, ProductKind, Quantity, Refusal, Rulebook,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Remedy {
    Connect,
    Build(String),
    Work(Hex),
    Learn {
        technology: String,
        building: String,
    },
    FindLuxury,
}

struct Tried {
    remedy: Remedy,
    cost: Quantity,
    mood: Mood,
}

impl Mood {
    fn suffering(&self, cause: Cause) -> u32 {
        self.unhappy.get(&cause).copied().unwrap_or_default()
    }
}

impl Observation {
    fn mood_with_building(
        &self,
        book: &Rulebook,
        city: &CityView,
        product: Product,
    ) -> Option<Mood> {
        let effects = &self.effects;
        let content = book.content();
        let (with, _) = effects.with_building(content, product.id, city.city, self.round)?;
        self.recounted(book, &with, city.clone()).mood
    }

    fn buildings_to_try(&self, book: &Rulebook, city: &CityView) -> Vec<Tried> {
        let offers = book.offers(city, &self.effects);
        let buildings = offers.filter(|(product, _)| product.kind == ProductKind::Building);
        let tried = buildings.filter_map(|(product, refusal)| {
            let building = product.id.to_owned();
            let remedy = match refusal {
                None => Remedy::Build(building),
                Some(Refusal::Locked(technology)) => Remedy::Learn {
                    technology,
                    building,
                },
                Some(_) => return None,
            };
            Some(Tried {
                remedy,
                cost: product.cost.unwrap_or_default(),
                mood: self.mood_with_building(book, city, product)?,
            })
        });
        tried.collect()
    }

    fn hexes_to_try(&self, book: &Rulebook, city: &CityView) -> Vec<Tried> {
        let idle = city.territory.iter();
        let idle = idle.filter(|at| **at != city.at && !city.worked_tiles.contains(at));
        let tried = idle.filter_map(|&at| {
            let mood = self.preview_lock(book, city, at).ok()?.mood?;
            Some(Tried {
                remedy: Remedy::Work(at),
                cost: Quantity::ZERO,
                mood,
            })
        });
        tried.collect()
    }

    pub fn remedies(&self, book: &Rulebook, city: &CityView) -> BTreeMap<Cause, Vec<Remedy>> {
        let Some(mood) = city.mood.as_ref().filter(|mood| mood.unhappy() > 0) else {
            return BTreeMap::new();
        };
        let buildings = self.buildings_to_try(book, city);
        let hexes = self.hexes_to_try(book, city);
        let best = |tried: &[Tried], cause, is_kind: fn(&Remedy) -> bool| {
            let helps = tried.iter().filter(|it| {
                is_kind(&it.remedy)
                    && it.mood.suffering(cause) < mood.suffering(cause)
                    && it.mood.unhappy() < mood.unhappy()
            });
            let best = helps.min_by_key(|it| {
                let tally = it.mood.tally();
                (tally.unhappy, Reverse(tally.happy), it.cost)
            });
            best.map(|it| it.remedy.clone())
        };
        let causes = mood.unhappy.keys();
        let answers = causes.map(|&cause| {
            let connect = (cause == Cause::Isolation).then_some(Remedy::Connect);
            let build = best(&buildings, cause, |it| matches!(it, Remedy::Build(_)));
            let work = best(&hexes, cause, |it| matches!(it, Remedy::Work(_)));
            let learn = best(&buildings, cause, |it| matches!(it, Remedy::Learn { .. }));
            let found = connect.into_iter().chain(build).chain(work).chain(learn);
            let mut found: Vec<_> = found.collect();
            if found.is_empty() {
                found.push(Remedy::FindLuxury);
            }
            (cause, found)
        });
        answers.collect()
    }
}
