use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::content::Wishes;
use crate::{
    CityView, Effects, Hex, MapView, Resource, ResourceKind, Rulebook, Situation, WORK_RADIUS,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Occasion {
    pub luxury: Resource,
    pub until: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Festivity {
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    known: BTreeSet<Resource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) wish: Option<Occasion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) celebration: Option<Occasion>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Resolved {
    pub(crate) asks_for: Option<Resource>,
    pub(crate) celebrates: Option<Resource>,
}

pub(crate) struct Deposits(Vec<Deposit>);

struct Deposit {
    at: Hex,
    luxury: Resource,
    is_foreign: bool,
}

pub(crate) struct Townsfolk<'a> {
    pub(crate) at: Hex,
    pub(crate) population: u32,
    pub(crate) receives: BTreeSet<Resource>,
    pub(crate) asked_elsewhere: &'a BTreeSet<Resource>,
}

impl Occasion {
    pub fn lasts(&self, settlement: u32) -> bool {
        self.until >= settlement
    }

    pub fn turns_left(&self, round: u32) -> u32 {
        self.until.saturating_sub(round)
    }
}

impl Rulebook {
    pub(crate) fn wishes(&self) -> Option<&Wishes> {
        self.content.celebration.as_ref()
    }

    pub fn rounds_in_a_celebration(&self) -> Option<u32> {
        self.wishes().map(|wishes| wishes.rounds.get().into())
    }

    pub fn citizens_who_ask(&self) -> Option<u32> {
        self.wishes()
            .map(|wishes| wishes.smallest_city.get().into())
    }

    pub fn percent_faster_in_a_celebration(&self, effects: &Effects, city: &CityView) -> u32 {
        let growth = |celebrating| {
            let situation = Situation {
                celebrating,
                ..city.situation(0)
            };
            effects.growth(&self.content, situation)
        };
        growth(true).saturating_sub(growth(false))
    }

    pub(crate) fn is_luxury(&self, resource: Resource) -> bool {
        self.resource_kind(resource) == Some(ResourceKind::Luxury)
    }
}

impl Deposits {
    pub(crate) fn on(map: &MapView, book: &Rulebook) -> Self {
        let tiles = map.tiles.iter();
        let deposits = tiles.filter_map(|(&at, seen)| {
            let luxury = seen.tile.resource.filter(|&it| book.is_luxury(it))?;
            let is_foreign = seen.foreign_owner.is_some();
            Some(Deposit {
                at,
                luxury,
                is_foreign,
            })
        });
        Self(deposits.collect())
    }

    fn worth_asking_for(
        &self,
        city: &Townsfolk,
        known: &BTreeSet<Resource>,
        previous: Option<Resource>,
    ) -> Option<Resource> {
        let distance = |it: &Deposit| it.at.distance(city.at);
        let near = self.0.iter();
        let near = near.filter(|it| distance(it) <= u32::from(WORK_RADIUS));
        let near: BTreeSet<_> = near.map(|it| it.luxury).collect();
        let within_reach = self.0.iter().filter(|it| !it.is_foreign);
        let novel =
            within_reach.filter(|it| !near.contains(&it.luxury) && !known.contains(&it.luxury));
        let best = novel.min_by_key(|it| {
            let is_shared = city.asked_elsewhere.contains(&it.luxury);
            (previous == Some(it.luxury), is_shared, distance(it), it.at)
        });
        best.map(|it| it.luxury)
    }
}

impl Festivity {
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub(crate) fn lasts(&self, settlement: u32) -> bool {
        self.celebration.is_some_and(|it| it.lasts(settlement))
    }

    pub(crate) fn settle<'a>(
        &mut self,
        wishes: &Wishes,
        city: &Townsfolk,
        round: u32,
        deposits: impl FnOnce() -> &'a Deposits,
    ) -> Resolved {
        self.celebration = self.celebration.filter(|it| it.lasts(round + 1));
        self.known.extend(&city.receives);
        let arrived = self.wish.filter(|it| self.known.contains(&it.luxury));
        if let Some(Occasion { luxury, .. }) = arrived {
            let until = round + u32::from(wishes.rounds.get());
            self.wish = None;
            self.celebration = Some(Occasion { luxury, until });
            return Resolved {
                celebrates: Some(luxury),
                ..Resolved::default()
            };
        }
        let is_waiting = self.wish.is_some_and(|it| it.lasts(round + 1));
        if self.celebration.is_some() || is_waiting {
            return Resolved::default();
        }
        let previous = self.wish.take().map(|it| it.luxury);
        if city.population < wishes.smallest_city.get().into() {
            return Resolved::default();
        }
        let next = deposits().worth_asking_for(city, &self.known, previous);
        let until = round + u32::from(wishes.patience.get());
        self.wish = next.map(|luxury| Occasion { luxury, until });
        Resolved {
            asks_for: next.filter(|_| next != previous),
            ..Resolved::default()
        }
    }

    pub(crate) fn check(&self, book: &Rulebook, asks: bool, round: u32) -> Result<(), String> {
        if self.is_empty() {
            return Ok(());
        }
        let Some(wishes) = book.wishes().filter(|_| asks) else {
            return Err("nobody celebrates here".into());
        };
        let is_timely = |it: Occasion, most: u32| {
            let last = round.saturating_add(most);
            (round..=last).contains(&it.until)
        };
        let mut named = self.known.iter().copied();
        if let Some(other) = named.find(|&it| !book.is_luxury(it)) {
            return Err(format!("{:?} is no luxury", other.id()));
        }
        let [rounds, patience] = [wishes.rounds, wishes.patience].map(|it| u32::from(it.get()));
        let is_possible = match (self.wish, self.celebration) {
            (None, None) => true,
            (Some(wish), None) => {
                let is_novel = book.is_luxury(wish.luxury) && !self.known.contains(&wish.luxury);
                is_novel && is_timely(wish, patience)
            }
            (None, Some(it)) => self.known.contains(&it.luxury) && is_timely(it, rounds),
            (Some(_), Some(_)) => false,
        };
        if is_possible {
            Ok(())
        } else {
            Err("impossible wish or celebration".into())
        }
    }
}
