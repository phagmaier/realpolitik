use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::content::Era;
use crate::definition::Rules;
use crate::{ActorId, Content, Effects, Quantity};

pub(crate) type Discoveries = BTreeMap<ActorId, BTreeSet<String>>;

impl Content {
    pub(crate) fn research_order<'a>(
        &'a self,
        goals: impl IntoIterator<Item = &'a String>,
        known: impl Fn(&str) -> bool,
    ) -> Result<VecDeque<String>, String> {
        let mut ordered = VecDeque::new();
        let mut added = BTreeSet::new();
        let mut visiting = BTreeSet::new();
        let mut stack = Vec::new();
        for goal in goals {
            stack.push((goal, false));
            while let Some((id, finish)) = stack.pop() {
                if finish {
                    visiting.remove(id);
                    added.insert(id);
                    ordered.push_back(id.clone());
                    continue;
                }
                let tech = self
                    .technology(id)
                    .ok_or_else(|| format!("no technology {id:?}"))?;
                if known(id) || added.contains(id) {
                    continue;
                }
                if !visiting.insert(id) {
                    return Err(format!(
                        "entries.{id}.source.technology.prerequisites: cycle via {visiting:?}"
                    ));
                }
                stack.push((id, true));
                stack.extend(
                    tech.prerequisites
                        .iter()
                        .rev()
                        .map(|parent| (parent, false)),
                );
            }
        }
        Ok(ordered)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Research {
    pub(crate) queue: VecDeque<String>,
    progress: BTreeMap<String, Quantity>,
    overflow: Quantity,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ResearchView {
    pub known: Vec<String>,
    pub queue: VecDeque<String>,
    pub progress: BTreeMap<String, Quantity>,
    pub overflow: Quantity,
    pub science: Quantity,
    pub era: Option<Era>,
    pub cost: Option<Quantity>,
    pub turns: Option<i128>,
    pub stalled: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ResearchReport {
    pub science: Quantity,
    pub completed: Vec<String>,
    pub overflow: Quantity,
}

impl Rules {
    fn research_cost(&self, id: &str, cities: usize, discoveries: &Discoveries) -> Quantity {
        let base = self.content.technology(id).unwrap().cost.get();
        let holders = discoveries
            .values()
            .filter(|set| set.contains(id))
            .count()
            .min(7);
        let percent = 100 + 10 * cities.saturating_sub(1) - 4 * holders;
        Quantity(i128::from(base) * percent as i128)
    }
}

impl Research {
    pub(crate) fn validate(&self, content: &Content, effects: &Effects) -> Result<(), String> {
        let queue = content.research_order(&self.queue, |id| effects.has(id))?;
        if queue != self.queue {
            return Err("invalid saved research queue".into());
        }
        for (id, progress) in &self.progress {
            if content.technology(id).is_none() || effects.has(id) || *progress <= Quantity::ZERO {
                return Err(format!("invalid saved research progress for {id:?}"));
            }
        }
        Ok(())
    }

    pub(crate) fn settle(
        &mut self,
        rules: &Rules,
        cities: usize,
        science: Quantity,
        discoveries: &Discoveries,
    ) -> ResearchReport {
        let mut completed = Vec::new();
        if !self.queue.is_empty() {
            self.overflow = self.overflow + science;
        }
        while let Some(id) = self.queue.front() {
            let cost = rules.research_cost(id, cities, discoveries);
            let paid = self.progress.remove(id).unwrap_or_default() + self.overflow;
            if paid < cost {
                if paid != Quantity::ZERO {
                    self.progress.insert(id.clone(), paid);
                }
                self.overflow = Quantity::ZERO;
                break;
            }
            self.overflow = paid - cost;
            completed.push(self.queue.pop_front().unwrap());
        }
        ResearchReport {
            science,
            completed,
            overflow: self.overflow,
        }
    }

    pub(crate) fn view(
        &self,
        rules: &Rules,
        cities: usize,
        effects: &Effects,
        science: Quantity,
        discoveries: &Discoveries,
    ) -> ResearchView {
        let current = self.queue.front();
        let cost = current.map(|id| rules.research_cost(id, cities, discoveries));
        let remaining = current.zip(cost).map(|(id, cost)| {
            cost - self.progress.get(id).copied().unwrap_or_default() - self.overflow
        });
        let turns = remaining.and_then(|left| {
            if left <= Quantity::ZERO {
                Some(1)
            } else if science == Quantity::ZERO {
                None
            } else {
                Some((left.0 + science.0 - 1) / science.0)
            }
        });
        ResearchView {
            known: rules
                .content
                .entries
                .keys()
                .filter(|id| rules.content.technology(id).is_some() && effects.has(id))
                .cloned()
                .collect(),
            queue: self.queue.clone(),
            progress: self.progress.clone(),
            overflow: self.overflow,
            science,
            era: current.map(|id| rules.content.technology(id).unwrap().era),
            cost,
            turns,
            stalled: (current.is_some() && turns.is_none()).then_some("no_science"),
        }
    }
}
