use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use serde::{Deserialize, Serialize};

use crate::network::{Link, LinkId, Network, Paved, Place, RoadCondition};
use crate::{ActorId, CityView, Hex, MapView, Observation, Refusal, Rulebook};

pub(crate) const CITIZENS_PER_UNHAPPY: u32 = 3;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PassageRight {
    pub link: LinkId,
    pub empire: ActorId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct KnownRight {
    #[serde(flatten)]
    pub right: PassageRight,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub partly: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Cover {
    until: Option<u32>,
    partly: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkChange {
    Passage(bool),
    Condition(RoadCondition),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct KnownLink {
    #[serde(flatten)]
    pub link: Link,
    pub permitted: bool,
    pub informed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Connection {
    Connected(Route),
    Isolated {
        unhappy: u32,
        blocked_by: Vec<LinkId>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Route {
    pub cost: u64,
    pub links: Vec<LinkId>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub uncertain: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Permit {
    from: Hex,
    to: Hex,
    empire: ActorId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    until: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<Permit>", into = "Vec<Permit>")]
pub(crate) struct Rights(BTreeMap<(Hex, Hex, ActorId), Option<u32>>);

pub(crate) struct Access<'a> {
    pub(crate) rights: &'a Rights,
    pub(crate) actor: ActorId,
    pub(crate) round: u32,
    pub(crate) city_states: &'a BTreeSet<ActorId>,
}

#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Path {
    unusable: usize,
    cost: u64,
    length: usize,
    links: Vec<usize>,
}

impl From<Rights> for Vec<Permit> {
    fn from(rights: Rights) -> Self {
        let permits = rights.0.into_iter();
        permits
            .map(|((from, to, empire), until)| Permit {
                from,
                to,
                empire,
                until,
            })
            .collect()
    }
}

impl TryFrom<Vec<Permit>> for Rights {
    type Error = String;

    fn try_from(permits: Vec<Permit>) -> Result<Self, String> {
        let mut rights = BTreeMap::new();
        for permit in permits {
            let step = (permit.from, permit.to, permit.empire);
            if rights.insert(step, permit.until).is_some() {
                return Err(format!(
                    "passage from {} is listed twice for empire {}",
                    permit.from, permit.empire.0
                ));
            }
        }
        Ok(Self(rights))
    }
}

impl Rights {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn grant<I: Iterator<Item = Hex>>(
        &mut self,
        link: &Link,
        empire: ActorId,
        until: Option<u32>,
        roads_beside: impl Fn(Hex) -> I,
    ) {
        self.withdraw(link, empire, roads_beside);
        let steps = link.steps().map(|(from, to)| ((from, to, empire), until));
        self.0.extend(steps);
    }

    pub(crate) fn withdraw<I: Iterator<Item = Hex>>(
        &mut self,
        link: &Link,
        empire: ActorId,
        roads_beside: impl Fn(Hex) -> I,
    ) {
        let still_open: BTreeSet<_> = link.steps().filter(|(from, to)| from == to).collect();
        for &at in link.hexes.iter() {
            if !still_open.contains(&(at, at))
                && let Some(until) = self.0.remove(&(at, at, empire))
            {
                for next in roads_beside(at) {
                    self.0.entry((at, next, empire)).or_insert(until);
                }
            }
        }
        for (from, to) in link.steps() {
            self.0.remove(&(from, to, empire));
        }
    }

    pub(crate) fn over(&self, link: &Link, empire: ActorId, round: u32) -> Option<Cover> {
        let end = |from, to| {
            let until = self.0.get(&(from, to, empire))?;
            Some(until.unwrap_or(u32::MAX)).filter(|&end| round < end)
        };
        let ends = link
            .steps()
            .map(|(from, to)| end(from, to).max(end(from, from)));
        let first = ends.clone().flatten().min()?;
        Some(Cover {
            until: (first < u32::MAX).then_some(first),
            partly: ends.into_iter().any(|end| end.is_none()),
        })
    }

    pub(crate) fn hexes_open_to(&self, empire: ActorId, round: u32) -> BTreeSet<Hex> {
        let own = self.of(empire).0.into_iter();
        own.filter(|(_, until)| until.is_none_or(|end| round < end))
            .map(|((from, ..), _)| from)
            .collect()
    }

    pub(crate) fn of(&self, empire: ActorId) -> Self {
        let own = self.0.iter().filter(|((.., holder), _)| *holder == empire);
        Self(own.map(|(&step, &until)| (step, until)).collect())
    }

    pub(crate) fn concerning(
        &self,
        actor: ActorId,
        links: &[KnownLink],
        round: u32,
    ) -> Vec<KnownRight> {
        let holders: BTreeSet<_> = self.0.keys().map(|&(.., empire)| empire).collect();
        if holders.is_empty() {
            return Vec::new();
        }
        let foreign = links.iter().filter(|known| known.link.controller.is_some());
        foreign
            .flat_map(|KnownLink { link, .. }| {
                let concerned = holders
                    .iter()
                    .filter(move |&&empire| link.controller == Some(actor) || empire == actor);
                concerned.filter_map(move |&empire| {
                    let Cover { until, partly } = self.over(link, empire, round)?;
                    let right = PassageRight {
                        link: link.id,
                        empire,
                        until,
                    };
                    Some(KnownRight { right, partly })
                })
            })
            .collect()
    }

    pub(crate) fn validate(
        &self,
        road_owner: impl Fn(Hex) -> Option<ActorId>,
        is_seat: impl Fn(ActorId) -> bool,
    ) -> Result<(), String> {
        for &(from, to, empire) in self.0.keys() {
            let is_foreign = road_owner(from).is_some_and(|owner| owner != empire);
            if from.distance(to) > 1 || !is_foreign || !is_seat(empire) {
                return Err(format!(
                    "invalid saved passage right of empire {} at {from}",
                    empire.0
                ));
            }
        }
        Ok(())
    }
}

impl Access<'_> {
    pub(crate) fn permits(&self, link: &Link) -> bool {
        let is_open = |owner| owner == self.actor || self.city_states.contains(&owner);
        link.controller.is_none_or(is_open)
            || (self.rights.over(link, self.actor, self.round)).is_some_and(|cover| !cover.partly)
    }

    pub(crate) fn known_links(
        &self,
        network: &Network,
        informed: &BTreeSet<Hex>,
    ) -> Vec<KnownLink> {
        let links = network.links().map(|link| KnownLink {
            permitted: self.permits(link),
            informed: !informed.is_empty() && link.hexes.iter().all(|at| informed.contains(at)),
            link: link.clone(),
        });
        links.collect()
    }
}

impl KnownLink {
    fn is_usable(&self) -> bool {
        self.permitted && self.link.condition == RoadCondition::Complete
    }

    fn after(&self, change: LinkChange, may_close: impl Fn(ActorId) -> bool) -> Self {
        let mut known = self.clone();
        match change {
            LinkChange::Passage(open) => {
                known.permitted = open || !known.link.controller.is_some_and(may_close);
            }
            LinkChange::Condition(condition) => {
                known.link.condition = condition;
                known.informed = true;
            }
        }
        known
    }
}

impl Connection {
    pub fn pays(&self) -> bool {
        matches!(self, Self::Connected(route) if !route.links.is_empty())
    }

    pub fn is_isolated(&self) -> bool {
        matches!(self, Self::Isolated { .. })
    }

    pub fn obstacles<'a>(
        &'a self,
        known: &'a [KnownLink],
    ) -> impl Iterator<Item = &'a KnownLink> + 'a {
        let blocked_by = match self {
            Self::Connected(_) => &[][..],
            Self::Isolated { blocked_by, .. } => blocked_by,
        };
        let ids = blocked_by.iter();
        ids.filter_map(|id| known.iter().find(|known| known.link.id == *id))
    }

    pub(crate) fn for_population(self, population: u32) -> Self {
        match self {
            Self::Isolated { blocked_by, .. } => Self::Isolated {
                unhappy: population / CITIZENS_PER_UNHAPPY,
                blocked_by,
            },
            connected => connected,
        }
    }

    pub(crate) fn links(&self) -> &[LinkId] {
        match self {
            Self::Connected(route) => &route.links,
            Self::Isolated { .. } => &[],
        }
    }
}

pub(crate) fn connections(
    links: &[KnownLink],
    is_certain: impl Fn(&KnownLink) -> bool,
    cities: impl IntoIterator<Item = (Hex, u32)>,
) -> Vec<Connection> {
    let mut cities = cities.into_iter().peekable();
    let Some(&(capital, _)) = cities.peek() else {
        return Vec::new();
    };
    let paths = paths(capital, links);
    cities
        .map(|(at, population)| {
            let path = paths.get(&(at, at));
            let on_path = path.iter().flat_map(|path| &path.links);
            let on_path = on_path.map(|&index| &links[index]);
            match path {
                Some(path) if path.unusable == 0 => Connection::Connected(Route {
                    cost: path.cost,
                    uncertain: !on_path.clone().all(&is_certain),
                    links: on_path.map(|known| known.link.id).collect(),
                }),
                _ => Connection::Isolated {
                    unhappy: population / CITIZENS_PER_UNHAPPY,
                    blocked_by: on_path
                        .filter(|known| !known.is_usable())
                        .map(|known| known.link.id)
                        .collect(),
                },
            }
        })
        .collect()
}

fn may_change_a_route<'a>(
    links: &[KnownLink],
    mut cities: impl Iterator<Item = (Hex, &'a Connection)> + Clone,
    after: &KnownLink,
) -> bool {
    let id = after.link.id;
    let mut leads_on = |end: Place| {
        let node = end.node();
        let mut others = links.iter().filter(|other| other.link.id != id);
        cities.clone().any(|(at, _)| (at, at) == node)
            || others.any(|other| {
                let mut ends = other.link.ends.iter();
                other.is_usable() && ends.any(|end| end.node() == node)
            })
    };
    let is_open_way = after.is_usable() && after.link.ends.into_iter().all(&mut leads_on);
    is_open_way || cities.any(|(_, connection)| connection.links().contains(&id))
}

fn paths(from: Hex, links: &[KnownLink]) -> BTreeMap<(Hex, Hex), Path> {
    let ends: Vec<_> = links
        .iter()
        .map(|known| known.link.ends.map(|end| end.node()))
        .collect();
    let mut leaving = BTreeMap::<_, Vec<usize>>::new();
    for (index, ends) in ends.iter().enumerate() {
        for &end in ends {
            leaving.entry(end).or_default().push(index);
        }
    }
    let mut best = BTreeMap::new();
    let mut open = BinaryHeap::from([Reverse((Path::default(), (from, from)))]);
    while let Some(Reverse((path, at))) = open.pop() {
        if best.contains_key(&at) {
            continue;
        }
        for &index in leaving.get(&at).into_iter().flatten() {
            let to = ends[index][usize::from(ends[index][0] == at)];
            if !best.contains_key(&to) {
                let mut onward = path.clone();
                onward.unusable += usize::from(!links[index].is_usable());
                onward.cost += u64::from(links[index].link.cost);
                onward.length += 1;
                onward.links.push(index);
                open.push(Reverse((onward, to)));
            }
        }
        best.insert(at, path);
    }
    best
}

impl MapView {
    pub fn is_certain(&self, known: &KnownLink) -> bool {
        let mut hexes = known.link.hexes.iter();
        known.informed || hexes.all(|at| self.visible.contains(at))
    }
}

impl Observation {
    pub fn may_close(&self, owner: ActorId) -> bool {
        owner != self.map.actor && !self.city_states.contains_key(&owner)
    }

    pub fn preview_link(
        &self,
        book: &Rulebook,
        id: LinkId,
        change: LinkChange,
    ) -> Result<Vec<CityView>, Refusal> {
        let mut links = self.links.to_vec();
        let known = links
            .iter_mut()
            .find(|known| known.link.id == id)
            .ok_or(Refusal::NoSuchLink(id))?;
        *known = known.after(change, |owner| self.may_close(owner));
        Ok(self.with_links(book, &links))
    }

    pub fn may_change_a_route(&self, known: &KnownLink, change: LinkChange) -> bool {
        let cities = self.cities.iter().map(|city| (city.at, &city.connection));
        let after = known.after(change, |owner| self.may_close(owner));
        may_change_a_route(&self.links, cities, &after)
    }

    pub fn preview_roads(&self, book: &Rulebook, hexes: &[Hex]) -> Vec<CityView> {
        self.with_links(book, &self.links_with(hexes, None))
    }

    pub(crate) fn links_with(&self, hexes: &[Hex], founded: Option<&CityView>) -> Vec<KnownLink> {
        let mut network = Network::clone(&self.network);
        let hexes: BTreeSet<_> = hexes.iter().chain(founded.map(|city| &city.at)).collect();
        let informed = self.links.iter().filter(|known| known.informed);
        let informed = informed.flat_map(|known| known.link.hexes.iter());
        let mut informed: BTreeSet<_> = informed.chain(hexes.iter().copied()).copied().collect();
        for &at in hexes {
            let mut cities = self.cities.iter().chain(founded);
            let own = cities.any(|city| city.territory.contains(&at));
            let seen = self.map.tiles.get(&at);
            let owner = if own {
                Some(self.map.actor)
            } else {
                seen.and_then(|seen| seen.foreign_owner)
            };
            let road = Paved {
                owner,
                is_center: network.road(at).is_some_and(|road| road.is_center)
                    || founded.is_some_and(|city| city.at == at),
                condition: RoadCondition::Complete,
            };
            network.set(at, Some(road));
        }
        for &at in founded.iter().flat_map(|city| &city.territory) {
            if let Some(road) = network.road(at) {
                let owner = Some(self.map.actor);
                network.set(at, Some(Paved { owner, ..road }));
            }
        }
        informed.extend(self.rights.hexes_open_to(self.map.actor, self.round));
        let access = Access {
            rights: &self.rights,
            actor: self.map.actor,
            round: self.round,
            city_states: &self.city_states.keys().copied().collect(),
        };
        access.known_links(&network, &informed)
    }

    fn with_links(&self, book: &Rulebook, links: &[KnownLink]) -> Vec<CityView> {
        let changed = self.rejoined(book, links, None);
        self.all_recounted(book, &self.effects, changed)
    }

    pub(crate) fn rejoined(
        &self,
        book: &Rulebook,
        links: &[KnownLink],
        founded: Option<&CityView>,
    ) -> Vec<CityView> {
        let is_certain = |known: &KnownLink| self.map.is_certain(known);
        let is_founded = |city: &CityView| founded.is_some_and(|it| it.city == city.city);
        let cities = self.cities.iter().chain(founded);
        let places = cities.clone().map(|city| (city.at, city.population));
        let connections = connections(links, is_certain, places);
        let resources = self.stocks(book, cities.clone(), &connections);
        let after = connections.into_iter().zip(resources);
        let changed = cities.zip(after).filter(|(city, (connection, resources))| {
            is_founded(city) || city.connection != *connection || city.resources != *resources
        });
        let changed = changed.map(|(city, (connection, resources))| CityView {
            connection,
            resources,
            ..city.clone()
        });
        changed.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roll(state: &mut u64, sides: u64) -> u64 {
        *state = state
            .wrapping_mul(0x5851f42d4c957f2d)
            .wrapping_add(0x14057b7ef767814f);
        (*state >> 33) % sides
    }

    fn place(number: u64) -> Hex {
        Hex {
            column: number as u16,
            row: 0,
        }
    }

    fn known(number: u64, ends: [Hex; 2], cost: u32) -> KnownLink {
        KnownLink {
            link: Link {
                id: LinkId {
                    from: place(number),
                    toward: place(number),
                },
                ends: ends.map(Place::At),
                hexes: ends.into(),
                cost,
                controller: None,
                condition: RoadCondition::Complete,
            },
            permitted: true,
            informed: true,
        }
    }

    fn walks(
        links: &[KnownLink],
        to: Hex,
        at: Hex,
        path: &Path,
        visited: &[Hex],
        found: &mut Vec<Path>,
    ) {
        if at == to {
            found.push(path.clone());
            return;
        }
        for (index, link) in links.iter().enumerate() {
            let ends = [link.link.hexes[0], link.link.hexes[1]];
            for [from, next] in [ends, [ends[1], ends[0]]] {
                if from == at && !visited.contains(&next) {
                    let mut path = path.clone();
                    path.unusable += usize::from(!link.is_usable());
                    path.cost += u64::from(link.link.cost);
                    path.length += 1;
                    path.links.push(index);
                    let visited = [visited, &[next]].concat();
                    walks(links, to, next, &path, &visited, found);
                }
            }
        }
    }

    fn random_links(state: &mut u64) -> Vec<KnownLink> {
        let mut links = Vec::new();
        for number in 0..3 + roll(state, 7) {
            let from = roll(state, 5);
            let to = (from + 1 + roll(state, 4)) % 5;
            let cost = 1 + roll(state, 3) as u32;
            let mut link = known(number, [place(from), place(to)], cost);
            if roll(state, 5) == 0 {
                link.link.condition = RoadCondition::Damaged;
            }
            link.permitted = roll(state, 5) != 0;
            links.push(link);
        }
        links
    }

    #[test]
    fn a_change_said_to_matter_to_no_route_changes_none() {
        let mut state = 23;
        let (mut idle, mut changed) = (0, 0);
        for _ in 0..400 {
            let mut links = random_links(&mut state);
            let foreign = Some(ActorId(2));
            links.iter_mut().for_each(|it| it.link.controller = foreign);
            let cities = [0, 3, 4].map(|number| (place(number), 6));
            let routes = |links: &[KnownLink]| {
                let mut found = connections(links, |_| true, cities);
                for connection in &mut found {
                    if let Connection::Isolated { blocked_by, .. } = connection {
                        blocked_by.clear();
                    }
                }
                found
            };
            let before = routes(&links);
            let places = cities.map(|(at, _)| at).into_iter().zip(&before);
            for index in 0..links.len() {
                for change in [
                    LinkChange::Passage(true),
                    LinkChange::Passage(false),
                    LinkChange::Condition(RoadCondition::Complete),
                    LinkChange::Condition(RoadCondition::Damaged),
                ] {
                    let mut after = links.clone();
                    after[index] = links[index].after(change, |owner| owner != ActorId(1));
                    let differs = routes(&after) != before;
                    if may_change_a_route(&links, places.clone(), &after[index]) {
                        changed += usize::from(differs);
                    } else {
                        assert!(!differs, "{change:?} of {index} in {links:?}");
                        idle += 1;
                    }
                }
            }
        }
        assert!(idle > 1000 && changed > 500, "{idle} {changed}");
    }

    #[test]
    fn the_chosen_path_is_the_first_of_every_possible_path() {
        let mut state = 20;
        let (mut reached, mut cut_off, mut tied) = (0, 0, 0);
        for _ in 0..400 {
            let links = random_links(&mut state);
            let best = paths(place(0), &links);
            for to in (1..5).map(place) {
                let mut all = Vec::new();
                walks(
                    &links,
                    to,
                    place(0),
                    &Path::default(),
                    &[place(0)],
                    &mut all,
                );
                let rank =
                    |path: &Path| (path.unusable, path.cost, path.length, path.links.clone());
                all.sort_by_key(rank);
                assert_eq!(
                    best.get(&(to, to)).map(rank),
                    all.first().map(rank),
                    "{links:?}"
                );
                match &all[..] {
                    [] => cut_off += 1,
                    [first, second, ..]
                        if (first.unusable, first.cost) == (second.unusable, second.cost) =>
                    {
                        tied += 1
                    }
                    _ => reached += 1,
                }
            }
        }
        assert!(
            reached > 100 && cut_off > 100 && tied > 100,
            "{reached} {cut_off} {tied}"
        );
    }
}
