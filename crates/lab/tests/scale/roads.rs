use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use sim::{ActorId, Hex};

use crate::world::{EMPIRES, Land, SIZE, everywhere, roll};

pub struct Link {
    pub ends: [Hex; 2],
    pub cost: u32,
    controller: Option<ActorId>,
}

pub struct Network {
    pub roads: BTreeSet<Hex>,
    pub links: Vec<Link>,
    leaving: BTreeMap<Hex, Vec<usize>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Route {
    pub cost: u32,
    length: usize,
    pub links: Vec<usize>,
}

pub fn lay_roads(land: &Land) -> BTreeSet<Hex> {
    let paved = |at: &Hex| land.is_center(*at) || roll((at, "road"), 100) < 85;
    everywhere()
        .filter(|&at| land.owner(at).is_some() && land.is_passable(at))
        .filter(paved)
        .collect()
}

impl Network {
    pub fn derive(land: &Land, roads: BTreeSet<Hex>) -> Self {
        let onward = |at: Hex| SIZE.neighbors(at).filter(|next| roads.contains(next));
        let is_place = |at: Hex| {
            land.is_center(at)
                || onward(at).count() != 2
                || onward(at).any(|next| land.owner(next) != land.owner(at))
        };
        let mut links = Vec::new();
        for &start in roads.iter().filter(|&&at| is_place(at)) {
            for first in onward(start) {
                let (mut before, mut at, mut cost) = (start, first, 1);
                while !is_place(at) {
                    let next = onward(at).find(|&next| next != before).unwrap();
                    (before, at, cost) = (at, next, cost + 1);
                }
                if (start, first) < (at, before) {
                    links.push(Link {
                        ends: [start, at],
                        cost,
                        controller: land.owner(first),
                    });
                }
            }
        }
        let mut leaving: BTreeMap<Hex, Vec<usize>> = BTreeMap::new();
        for (id, link) in links.iter().enumerate() {
            for end in link.ends {
                leaving.entry(end).or_default().push(id);
            }
        }
        Self {
            roads,
            links,
            leaving,
        }
    }

    pub fn routes(&self, capital: Hex, usable: impl Fn(ActorId) -> bool) -> BTreeMap<Hex, Route> {
        let start = Route {
            cost: 0,
            length: 0,
            links: Vec::new(),
        };
        let mut best = BTreeMap::new();
        let mut pending = BinaryHeap::from([Reverse((start, capital))]);
        while let Some(Reverse((route, at))) = pending.pop() {
            if best.contains_key(&at) {
                continue;
            }
            for &id in self.leaving.get(&at).into_iter().flatten() {
                let link = &self.links[id];
                let to = link.ends[usize::from(link.ends[0] == at)];
                if link.controller.is_none_or(&usable) && !best.contains_key(&to) {
                    let mut onward = route.clone();
                    onward.cost += link.cost;
                    onward.length += 1;
                    onward.links.push(id);
                    pending.push(Reverse((onward, to)));
                }
            }
            best.insert(at, route);
        }
        best
    }
}

pub fn lets_through(traveler: ActorId, controller: ActorId) -> bool {
    controller == traveler || controller.0 > EMPIRES || controller.0.is_multiple_of(2)
}
