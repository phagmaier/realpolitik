use serde::{Deserialize, Serialize};
use serde_json::Value;
use sim::{
    ActorId, Checkpoint, Event, Observation, Order, Refusal, World, WorldDefinition, fingerprint,
};

use crate::Session;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Record {
    round: u32,
    actor: ActorId,
    order: Order,
    outcome: u64,
    state: Checkpoint,
}

impl Record {
    pub(crate) fn new(
        round: u32,
        actor: ActorId,
        order: &Order,
        outcome: &Result<Vec<Event>, Refusal>,
        world: &World,
    ) -> Self {
        Self {
            round,
            actor,
            order: order.clone(),
            outcome: fingerprint(&outcome.as_ref().map_err(ToString::to_string)),
            state: world.checkpoint(world.round() != round),
        }
    }

    fn difference(&self, index: usize, field: &str) -> String {
        format!(
            "order {} (round {}, actor {}, {}): first difference at {field}",
            index + 1,
            self.round,
            self.actor.0,
            serde_json::to_string(&self.order).unwrap()
        )
    }
}

impl Session {
    pub fn check_script<'a>(
        &self,
        initial: &WorldDefinition,
        mut orders: impl Iterator<Item = &'a Order>,
        exact: bool,
    ) -> Result<(), String> {
        if initial != &self.initial {
            return Err("different initial world".into());
        }
        let scripted = |record: &Record| !self.memories.contains_key(&record.actor);
        for (index, record) in self.history.iter().enumerate() {
            if !scripted(record) {
                continue;
            }
            let Some(order) = orders.next() else {
                return Err(record.difference(index, "missing order"));
            };
            if &record.order != order {
                let expected = serde_json::to_value(&record.order).unwrap();
                let actual = serde_json::to_value(order).unwrap();
                let field = first_difference(&expected, &actual, "order".into());
                return Err(record.difference(index, &format!("{field}; got {actual}")));
            }
        }
        if exact && let Some(order) = orders.next() {
            return Err(format!(
                "order {} (round {}, actor {}): unexpected {}",
                self.history.len() + 1,
                self.world.round(),
                self.world.map().actor.0,
                serde_json::to_string(order).unwrap()
            ));
        }
        Ok(())
    }

    pub fn replay(&self, rules: &str) -> Result<Observation, String> {
        let mut playback = Self::new(self.initial.clone(), rules)?;
        if playback.content_id != self.content_id {
            return Err("incompatible replay content".into());
        }
        for (index, record) in self.history.iter().enumerate() {
            if record.round != playback.world.round() {
                return Err(record.difference(index, "round"));
            }
            let result = playback.advance(record.actor, &record.order);
            let state = playback
                .world
                .checkpoint(playback.world.round() != record.round);
            if record.state != state {
                let field = first_difference(
                    &serde_json::to_value(&record.state).unwrap(),
                    &serde_json::to_value(state).unwrap(),
                    "state".into(),
                );
                return Err(record.difference(index, &field));
            }
            if record.outcome != fingerprint(&result.as_ref().map_err(ToString::to_string)) {
                return Err(record.difference(index, "outcome"));
            }
        }
        let [saved, played] = [&self.world, &playback.world]
            .map(|world| serde_json::to_value(world.position()).unwrap());
        if saved != played {
            return Err(format!(
                "saved position differs from the result of its {} orders: first difference at {}",
                self.history.len(),
                first_difference(&played, &saved, "position".into())
            ));
        }
        Ok(playback.world.observe())
    }
}

fn first_difference(expected: &Value, actual: &Value, field: String) -> String {
    match (expected, actual) {
        (Value::Object(left), Value::Object(right)) => {
            for key in left.keys().chain(right.keys()) {
                if left.get(key) != right.get(key) {
                    return first_difference(
                        &expected[key],
                        &actual[key],
                        format!("{field}.{key}"),
                    );
                }
            }
        }
        (Value::Array(left), Value::Array(right)) => {
            for i in 0..left.len().max(right.len()) {
                if left.get(i) != right.get(i) {
                    return first_difference(&expected[i], &actual[i], format!("{field}[{i}]"));
                }
            }
        }
        _ => {}
    }
    field
}
