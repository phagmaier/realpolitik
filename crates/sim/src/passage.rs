use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};
use std::fmt;
use std::num::NonZeroU32;

use serde::{Deserialize, Serialize};

use crate::definition::Rules;
use crate::exploration::Exploration;
use crate::{ActorId, CityView, Hex, Observation, Refusal, Rulebook};

const CITIZENS_PER_UNHAPPY: u32 = 3;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct LinkId(pub String);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkCondition {
    Unbuilt,
    #[default]
    Complete,
    Damaged,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkDefinition {
    pub id: LinkId,
    pub ends: [Hex; 2],
    pub cost: NonZeroU32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub controller: Option<ActorId>,
    #[serde(default)]
    pub condition: LinkCondition,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PassageRight {
    pub link: LinkId,
    pub empire: ActorId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkChange {
    Passage(bool),
    Condition(LinkCondition),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SeenLink {
    pub(crate) condition: LinkCondition,
    pub(crate) last_seen: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct KnownLink {
    pub id: LinkId,
    pub ends: [Hex; 2],
    pub cost: NonZeroU32,
    pub controller: Option<ActorId>,
    pub condition: LinkCondition,
    pub permitted: bool,
    pub last_seen: u32,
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

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Links {
    pub(crate) conditions: BTreeMap<LinkId, LinkCondition>,
    rights: Vec<PassageRight>,
}

#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Path {
    unusable: usize,
    cost: u64,
    length: usize,
    links: Vec<usize>,
}

impl fmt::Display for LinkCondition {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str(match self {
            Self::Unbuilt => "unbuilt",
            Self::Complete => "complete",
            Self::Damaged => "damaged",
        })
    }
}

impl LinkCondition {
    pub(crate) fn can_become(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::Unbuilt | Self::Damaged, Self::Complete) | (Self::Complete, Self::Damaged)
        )
    }
}

impl PassageRight {
    fn holds(&self, round: u32) -> bool {
        self.until.is_none_or(|end| round < end)
    }
}

impl KnownLink {
    fn is_usable(&self) -> bool {
        self.permitted && self.condition == LinkCondition::Complete
    }
}

impl Connection {
    pub fn pays(&self) -> bool {
        matches!(self, Self::Connected(route) if !route.links.is_empty())
    }

    pub fn is_isolated(&self) -> bool {
        matches!(self, Self::Isolated { .. })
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

impl Links {
    pub(crate) fn new(rules: &Rules, rights: &[PassageRight]) -> Self {
        let conditions = rules.links.iter();
        let mut links = Self {
            conditions: conditions
                .map(|(id, link)| (id.clone(), link.condition))
                .collect(),
            rights: Vec::new(),
        };
        for right in rights {
            links.grant(right.clone());
        }
        links
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.conditions.is_empty()
    }

    pub(crate) fn validate(
        &self,
        rules: &Rules,
        is_seat: impl Fn(ActorId) -> bool,
    ) -> Result<(), String> {
        if !self.conditions.keys().eq(rules.links.keys()) {
            return Err("saved links disagree with the initial world".into());
        }
        check_rights(&self.rights, rules, is_seat).map_err(|(index, _, problem)| {
            format!("invalid saved passage right {}: {problem}", index + 1)
        })
    }

    fn permits(&self, link: &LinkDefinition, empire: ActorId, round: u32) -> bool {
        link.controller
            .is_none_or(|controller| controller == empire)
            || self.has_right(&link.id, empire, round)
    }

    pub(crate) fn has_right(&self, link: &LinkId, empire: ActorId, round: u32) -> bool {
        self.rights
            .iter()
            .any(|right| right.link == *link && right.empire == empire && right.holds(round))
    }

    pub(crate) fn grant(&mut self, right: PassageRight) {
        self.withdraw(&right.link, right.empire);
        let after =
            |other: &PassageRight| (&other.link, other.empire) < (&right.link, right.empire);
        let place = self.rights.iter().filter(|other| after(other)).count();
        self.rights.insert(place, right);
    }

    pub(crate) fn withdraw(&mut self, link: &LinkId, empire: ActorId) {
        self.rights
            .retain(|right| (&right.link, right.empire) != (link, empire));
    }

    pub(crate) fn rights_concerning(
        &self,
        actor: ActorId,
        rules: &Rules,
        round: u32,
    ) -> Vec<PassageRight> {
        let concerns = |right: &&PassageRight| {
            right.empire == actor || rules.links[&right.link].controller == Some(actor)
        };
        let current = self.rights.iter().filter(|right| right.holds(round));
        current.filter(concerns).cloned().collect()
    }

    pub(crate) fn known(
        &self,
        exploration: &Exploration,
        rules: &Rules,
        round: u32,
    ) -> Vec<KnownLink> {
        let actor = exploration.view.actor;
        let is_familiar = |other: &ActorId| *other == actor || exploration.met.contains(other);
        let seen = exploration.links.iter();
        seen.map(|(id, seen)| {
            let link = &rules.links[id];
            KnownLink {
                id: id.clone(),
                ends: link.ends,
                cost: link.cost,
                controller: link.controller.filter(is_familiar),
                condition: seen.condition,
                permitted: self.permits(link, actor, round),
                last_seen: seen.last_seen,
            }
        })
        .collect()
    }
}

pub(crate) fn check_rights(
    rights: &[PassageRight],
    rules: &Rules,
    is_seat: impl Fn(ActorId) -> bool,
) -> Result<(), (usize, &'static str, String)> {
    for (index, right) in rights.iter().enumerate() {
        let invalid = |field, problem: &str| Err((index, field, problem.to_owned()));
        let Some(link) = rules.links.get(&right.link) else {
            return invalid("link", &format!("no link {:?}", right.link.0));
        };
        if link.controller.is_none() {
            return invalid("link", "nobody controls it, so anyone may use it");
        }
        if link.controller == Some(right.empire) {
            return invalid("empire", "it controls the link itself");
        }
        if !is_seat(right.empire) {
            return invalid("empire", "unknown actor");
        }
        let same =
            |other: &PassageRight| (&other.link, other.empire) == (&right.link, right.empire);
        if rights[..index].iter().any(same) {
            return invalid("link", "this right is listed twice");
        }
    }
    Ok(())
}

pub(crate) fn connections(
    links: &[KnownLink],
    round: u32,
    cities: impl IntoIterator<Item = (Hex, u32)>,
) -> Vec<Connection> {
    let mut cities = cities.into_iter().peekable();
    let Some(&(capital, _)) = cities.peek() else {
        return Vec::new();
    };
    let paths = paths(capital, links);
    cities
        .map(|(at, population)| {
            let path = paths.get(&at);
            let on_path = path.iter().flat_map(|path| &path.links);
            let on_path = on_path.map(|&index| &links[index]);
            match path {
                Some(path) if path.unusable == 0 => Connection::Connected(Route {
                    cost: path.cost,
                    uncertain: on_path.clone().any(|link| link.last_seen < round),
                    links: on_path.map(|link| link.id.clone()).collect(),
                }),
                _ => Connection::Isolated {
                    unhappy: population / CITIZENS_PER_UNHAPPY,
                    blocked_by: on_path
                        .filter(|link| !link.is_usable())
                        .map(|link| link.id.clone())
                        .collect(),
                },
            }
        })
        .collect()
}

fn paths(from: Hex, links: &[KnownLink]) -> BTreeMap<Hex, Path> {
    let mut leaving = BTreeMap::<Hex, Vec<usize>>::new();
    for (index, link) in links.iter().enumerate() {
        for end in link.ends {
            leaving.entry(end).or_default().push(index);
        }
    }
    let mut best = BTreeMap::new();
    let mut open = BinaryHeap::from([Reverse((Path::default(), from))]);
    while let Some(Reverse((path, at))) = open.pop() {
        if best.contains_key(&at) {
            continue;
        }
        for &index in leaving.get(&at).into_iter().flatten() {
            let link = &links[index];
            let to = link.ends[usize::from(link.ends[0] == at)];
            if !best.contains_key(&to) {
                let mut onward = path.clone();
                onward.unusable += usize::from(!link.is_usable());
                onward.cost += u64::from(link.cost.get());
                onward.length += 1;
                onward.links.push(index);
                open.push(Reverse((onward, to)));
            }
        }
        best.insert(at, path);
    }
    best
}

impl Observation {
    pub fn preview_link(
        &self,
        book: &Rulebook,
        id: &LinkId,
        change: LinkChange,
    ) -> Result<Vec<CityView>, Refusal> {
        let mut links = self.links.clone();
        let link = links
            .iter_mut()
            .find(|link| link.id == *id)
            .ok_or_else(|| Refusal::NoSuchLink(id.clone()))?;
        match change {
            LinkChange::Passage(open) => {
                let mut rights = self.passage_rights.iter();
                let by_right =
                    rights.any(|right| right.link == *id && right.empire == self.map.actor);
                link.permitted = open || (link.permitted && !by_right);
            }
            LinkChange::Condition(condition) => {
                link.condition = condition;
                link.last_seen = self.round;
            }
        }
        let cities = self.cities.iter().map(|city| (city.at, city.population));
        let connections = connections(&links, self.round, cities);
        let resources = self.stocks(book, &connections);
        let after = connections.into_iter().zip(resources);
        Ok(self
            .cities
            .iter()
            .zip(after)
            .filter(|(city, (connection, resources))| {
                city.connection != *connection || city.resources != *resources
            })
            .map(|(city, (connection, resources))| {
                self.with_connection(book, city, connection, resources)
            })
            .collect())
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
            for [from, next] in [link.ends, [link.ends[1], link.ends[0]]] {
                if from == at && !visited.contains(&next) {
                    let mut path = path.clone();
                    path.unusable += usize::from(!link.is_usable());
                    path.cost += u64::from(link.cost.get());
                    path.length += 1;
                    path.links.push(index);
                    let visited = [visited, &[next]].concat();
                    walks(links, to, next, &path, &visited, found);
                }
            }
        }
    }

    #[test]
    fn the_chosen_path_is_the_first_of_every_possible_path() {
        let mut state = 20;
        let (mut reached, mut cut_off, mut tied) = (0, 0, 0);
        for _ in 0..400 {
            let mut links = Vec::new();
            for number in 0..3 + roll(&mut state, 7) {
                let from = roll(&mut state, 5);
                let to = (from + 1 + roll(&mut state, 4)) % 5;
                links.push(KnownLink {
                    id: LinkId(format!("{number}")),
                    ends: [place(from), place(to)],
                    cost: NonZeroU32::new(1 + roll(&mut state, 3) as u32).unwrap(),
                    controller: None,
                    condition: match roll(&mut state, 5) {
                        0 => LinkCondition::Damaged,
                        _ => LinkCondition::Complete,
                    },
                    permitted: roll(&mut state, 5) != 0,
                    last_seen: 1,
                });
            }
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
                assert_eq!(best.get(&to).map(rank), all.first().map(rank), "{links:?}");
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
