use std::collections::BTreeSet;

use super::{Actor, Event, World, fingerprint};
use crate::content::{Amount, Effect, Granted, Kind, Yield};
use crate::{Hex, Quantity, SeenTile, UnitId};

fn mixed(value: u64) -> u64 {
    let mixed = (value ^ (value >> 33)).wrapping_mul(0xff51afd7ed558ccd);
    let mixed = (mixed ^ (mixed >> 33)).wrapping_mul(0xc4ceb9fe1a85ec53);
    mixed ^ (mixed >> 33)
}

fn flat(amount: Amount<u16>) -> u16 {
    let Amount::Flat(amount) = amount else {
        unreachable!("validated ruins")
    };
    amount
}

impl World {
    pub(crate) fn search_ruins(&mut self, unit: UnitId, at: Hex) -> Option<Event> {
        if !self.rules.empty_ruins(at) {
            return None;
        }
        let content = &self.rules.book.content;
        let useful = content.contents_of_ruins();
        let useful: Vec<_> = useful
            .filter(|(_, effect)| self.can_use(effect, at))
            .collect();
        let roll = mixed(fingerprint(&("ruins", self.rules.seed, at)));
        let (find, effect) = useful[(roll % useful.len() as u64) as usize];
        let (find, effect) = (find.to_owned(), effect.clone());
        self.receive(&effect, at);
        self.reveal();
        Some(Event::SearchedRuins { unit, at, find })
    }

    fn can_use(&self, effect: &Effect, at: Hex) -> bool {
        let Actor {
            empire,
            exploration,
            ..
        } = &self.actors[self.seat];
        match effect.kind {
            Kind::Pay(Yield::Science) => {
                let mut technologies = self.rules.book.technologies();
                technologies.any(|id| !empire.effects.has(id))
            }
            Kind::Pay(Yield::Culture) | Kind::Grant(Granted::Citizen) => !empire.cities.is_empty(),
            Kind::Chart => {
                let mut charted = self.rules.size.hexes_within(at, flat(effect.amount));
                charted.any(|hex| !exploration.view.tiles.contains_key(&hex))
            }
            _ => true,
        }
    }

    fn receive(&mut self, effect: &Effect, at: Hex) {
        let amount = flat(effect.amount);
        let paid = Quantity::whole(amount.into());
        let empire = &mut self.actors[self.seat].empire;
        match effect.kind {
            Kind::Pay(Yield::Gold) => empire.gold = empire.gold + paid,
            Kind::Pay(Yield::Science) => empire.research.receive(paid),
            Kind::Pay(Yield::Culture) => empire.cities[0].receive_culture(paid),
            Kind::Grant(Granted::Citizen) => empire.cities[0].receive_citizens(amount.into()),
            Kind::Chart => self.chart(at, amount),
            _ => unreachable!("validated ruins"),
        }
    }

    fn chart(&mut self, center: Hex, radius: u16) {
        let rules = &self.rules;
        let charted: BTreeSet<_> = rules.size.hexes_within(center, radius).collect();
        let view = &mut self.actors[self.seat].exploration.view;
        for &at in &charted {
            view.tiles.entry(at).or_insert_with(|| {
                let mut tile = rules.book.cleared(rules.tile(at));
                tile.road = None;
                SeenTile {
                    tile,
                    last_seen: self.round,
                    foreign_owner: None,
                    foreign_city: None,
                }
            });
            let beyond = rules.size.neighbors(at).filter(|to| charted.contains(to));
            let banks = beyond.map(|to| [at.min(to), at.max(to)]);
            view.rivers
                .extend(banks.filter(|edge| rules.rivers.contains(edge)));
        }
    }
}
