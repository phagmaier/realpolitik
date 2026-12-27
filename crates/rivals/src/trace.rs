use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fmt::Display;

use serde::Serialize;
use sim::Order;

pub(crate) type Points = i128;

const REPORTED_OPTIONS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Goal {
    Research,
    Explore,
    Settle,
    Produce,
    Improve,
    Claim,
    Invest,
    Hire,
    Finish,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Decision {
    pub order: Order,
    pub goal: Goal,
    pub continued: bool,
    pub options: Vec<Choice>,
    pub considered: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Choice {
    pub option: String,
    pub score: Points,
    pub factors: BTreeMap<&'static str, Points>,
}

impl Decision {
    pub fn finish() -> Self {
        Self {
            order: Order::EndTurn,
            goal: Goal::Finish,
            continued: false,
            options: Vec::new(),
            considered: 0,
        }
    }

    pub(crate) fn new<T: Display, const N: usize>(
        goal: Goal,
        order: Order,
        ranked: &[Candidate<T, N>],
    ) -> Self {
        Self {
            order,
            goal,
            continued: false,
            options: ranked
                .iter()
                .take(REPORTED_OPTIONS)
                .map(|candidate| Choice {
                    option: candidate.item.to_string(),
                    score: candidate.score,
                    factors: candidate.factors.into(),
                })
                .collect(),
            considered: ranked.len(),
        }
    }
}

pub(crate) struct Candidate<T, const N: usize> {
    pub(crate) item: T,
    pub(crate) score: Points,
    pub(crate) factors: [(&'static str, Points); N],
}

pub(crate) fn ranked<T: Clone + Ord, const N: usize>(
    candidates: impl IntoIterator<Item = Candidate<T, N>>,
) -> Vec<Candidate<T, N>> {
    let mut candidates: Vec<_> = candidates.into_iter().collect();
    candidates.sort_by_key(|candidate| (Reverse(candidate.score), candidate.item.clone()));
    candidates
}

pub(crate) fn resume_plan<T, const N: usize>(
    ranked: &mut [Candidate<T, N>],
    planned: impl Fn(&T) -> bool,
) -> bool {
    let Some(index) = ranked.iter().position(|option| planned(&option.item)) else {
        return false;
    };
    ranked[..=index].rotate_right(1);
    true
}
