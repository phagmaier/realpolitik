use rivals::{Decision, Turn};
use serde::Serialize;
use sim::{ActorId, Event, Observation, Order, Rulebook, Unresolved, WorldDefinition, fingerprint};

use crate::{Session, Travel};

const ORDER_LIMIT: usize = 4096;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RivalTurn {
    pub round: u32,
    pub actor: ActorId,
    pub observation: u64,
    pub decisions: Vec<Decision>,
    pub cut_short: Option<String>,
    pub unresolved: Vec<Unresolved>,
}

pub(crate) fn seats(initial: &WorldDefinition) -> impl Iterator<Item = ActorId> {
    let mut seats: Vec<_> = initial
        .rivals
        .iter()
        .filter(|rival| rival.computer)
        .map(|rival| rival.actor)
        .collect();
    seats.sort();
    seats.into_iter()
}

impl Session {
    pub fn start_trace(&mut self) {
        self.trace = Some(Vec::new());
    }

    pub fn take_trace(&mut self) -> Vec<RivalTurn> {
        self.trace.as_mut().map(std::mem::take).unwrap_or_default()
    }

    pub(crate) fn play_computer_turn(&mut self, travel: &mut Vec<Travel>) -> Event {
        let actor = self.world.map().actor;
        let mut memory = self.memories.remove(&actor).expect("computer seat");
        let mut turn = Turn::new(&mut memory);
        let handoff = self.follow(travel, |observation, book| turn.next(observation, book));
        self.memories.insert(actor, memory);
        handoff
    }

    fn follow(
        &mut self,
        travel: &mut Vec<Travel>,
        mut plan: impl FnMut(&Observation, &Rulebook) -> Decision,
    ) -> Event {
        let actor = self.world.map().actor;
        let round = self.world.round();
        let observation = self
            .trace
            .is_some()
            .then(|| fingerprint(&self.world.observe()));
        let mut decisions = Vec::new();
        let mut cut_short = None;
        let (unresolved, handoff) = loop {
            if cut_short.is_none() && decisions.len() == ORDER_LIMIT {
                cut_short = Some(format!("no end after {ORDER_LIMIT} orders"));
            }
            let decision = if cut_short.is_some() {
                Decision::finish()
            } else {
                plan(&self.world.observe(), self.world.rulebook())
            };
            let outcome = self.record(actor, &decision.order, false, travel);
            let ends = decision.order == Order::EndTurn;
            decisions.push(decision);
            match outcome {
                Err(refusal) => cut_short = Some(refusal.to_string()),
                Ok(events) if ends => {
                    let mut events = events.into_iter();
                    let (Some(Event::TurnEnded { unresolved, .. }), Some(handoff)) =
                        (events.next(), events.next())
                    else {
                        unreachable!("an ended turn hands over to the next seat")
                    };
                    break (unresolved, handoff);
                }
                Ok(_) => {}
            }
        };
        if let (Some(trace), Some(observation)) = (&mut self.trace, observation) {
            trace.push(RivalTurn {
                round,
                actor,
                observation,
                decisions,
                cut_short,
                unresolved,
            });
        }
        handoff
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use sim::UnitId;

    use super::*;

    #[test]
    fn a_refused_or_endless_plan_still_hands_the_turn_back() {
        let definition = json!({
            "map":{"columns":9,"rows":1,"tiles":[]}, "city_center":{"food":2}, "buildings":[],
            "settler":{"id":1,"at":{"column":0,"row":0}}, "rivals":[{"actor":2}],
            "units":[{"owner":2,"id":1,"kind":"settler","at":{"column":8,"row":0}}]
        });
        let endless = Order::SetResearch { queue: Vec::new() };
        for (order, orders, reason) in [
            (Order::FoundCity { settler: UnitId(9) }, 2, "settler 9"),
            (endless, ORDER_LIMIT + 1, "no end"),
        ] {
            let definition = serde_json::from_value(definition.clone()).unwrap();
            let rules = include_str!("../../../scenarios/rules/first-cities.json");
            let mut game = Session::new(definition, rules).unwrap();
            game.start_trace();
            game.play(ActorId(1), &Order::EndTurn).unwrap();
            let handoff = game.follow(&mut Vec::new(), |_, _| Decision {
                order: order.clone(),
                ..Decision::finish()
            });
            assert!(matches!(handoff, Event::Settled(accounts) if accounts.actor == ActorId(1)));
            let turn = game.take_trace().pop().unwrap();
            assert_eq!(turn.decisions.len(), orders);
            assert!(turn.cut_short.unwrap().contains(reason));
            assert_eq!(game.world().round(), 2);
        }
    }
}
