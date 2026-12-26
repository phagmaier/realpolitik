use serde::{Deserialize, Serialize};
use serde_json::Value;
use sim::{
    ActorId, Checkpoint, Event, Observation, Order, Refusal, World, WorldDefinition, fingerprint,
};

use crate::{Committed, Instruction, Session};

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Input<'a> {
    Order(&'a Order),
    Standing(&'a Instruction),
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Record {
    round: u32,
    actor: ActorId,
    order: Order,
    outcome: u64,
    state: Checkpoint,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    from_standing: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Instructed {
    pub(crate) after_orders: usize,
    pub(crate) instruction: Instruction,
}

impl Instructed {
    fn difference(&self, field: &str) -> String {
        format!(
            "standing order for unit {} after order {}: first difference at {field}",
            self.instruction.unit.0, self.after_orders
        )
    }
}

impl Record {
    pub(crate) fn new(
        round: u32,
        actor: ActorId,
        order: &Order,
        from_standing: bool,
        outcome: &Result<Vec<Event>, Refusal>,
        world: &World,
    ) -> Self {
        Self {
            round,
            actor,
            order: order.clone(),
            outcome: fingerprint(&outcome.as_ref().map_err(ToString::to_string)),
            state: world.checkpoint(world.round() != round),
            from_standing,
        }
    }

    fn first_difference(&self, played: &Self) -> Option<String> {
        if self == played {
            return None;
        }
        let [recorded, played] = [self, played].map(|record| serde_json::to_value(record).unwrap());
        let fields = [
            "round",
            "actor",
            "order",
            "from_standing",
            "state",
            "outcome",
        ];
        let differs = |field: &&str| recorded.get(field) != played.get(field);
        let field = fields.into_iter().find(differs)?;
        Some(first_difference(
            &recorded[field],
            &played[field],
            field.into(),
        ))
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
        mut script: impl Iterator<Item = Input<'a>>,
        exact: bool,
    ) -> Result<(), String> {
        if initial != &self.initial {
            return Err("different initial world".into());
        }
        let mut instructions = self.instructions.iter().peekable();
        for index in 0..=self.history.len() {
            while let Some(given) = instructions.next_if(|given| given.after_orders == index) {
                follows(Input::Standing(&given.instruction), script.next())
                    .map_err(|field| given.difference(&field))?;
            }
            let Some(record) = self.history.get(index) else {
                break;
            };
            if !record.from_standing && !self.memories.contains_key(&record.actor) {
                follows(Input::Order(&record.order), script.next())
                    .map_err(|field| record.difference(index, &field))?;
            }
        }
        if exact && let Some(input) = script.next() {
            return Err(format!(
                "order {} (round {}, actor {}): unexpected {}",
                self.history.len() + 1,
                self.world.round(),
                self.world.map().actor.0,
                serde_json::to_string(&input).unwrap()
            ));
        }
        Ok(())
    }

    pub fn replay(&self, rules: &str) -> Result<Observation, String> {
        let mut playback = Self::new(self.initial.clone(), rules)?;
        if playback.content_id != self.content_id {
            return Err("incompatible replay content".into());
        }
        let mut instructions = self.instructions.iter().peekable();
        for index in 0..=self.history.len() {
            while let Some(given) = instructions.next_if(|given| given.after_orders == index) {
                let _ = playback.instruct(given.instruction);
            }
            let Some(record) = self.history.get(index) else {
                break;
            };
            if playback.history.len() == index {
                let round = playback.world.round();
                let _ = playback.give(record.actor, &record.order, &mut Vec::new());
                if playback.world.round() != round {
                    playback.continue_standing(&mut Committed::default());
                }
            }
            if let Some(field) = record.first_difference(&playback.history[index]) {
                return Err(record.difference(index, &field));
            }
        }
        if let Some(extra) = playback.history.get(self.history.len()) {
            return Err(extra.difference(self.history.len(), "a step that was not recorded"));
        }
        let kept = |game: &Self| {
            [
                ("position", serde_json::to_value(game.world.position())),
                ("standing", serde_json::to_value(&game.standing)),
                ("detours", serde_json::to_value(&game.detours)),
            ]
            .map(|(part, value)| (part, value.unwrap()))
        };
        for ((part, saved), (_, played)) in kept(self).into_iter().zip(kept(&playback)) {
            if saved != played {
                return Err(format!(
                    "saved {part} differs from the result of its {} orders: first difference at {}",
                    self.history.len(),
                    first_difference(&played, &saved, part.into())
                ));
            }
        }
        if self.notices() != playback.notices() {
            let played = serde_json::to_value(playback.notices()).unwrap();
            let saved = serde_json::to_value(self.notices()).unwrap();
            return Err(format!(
                "saved notices differ from the result of its {} orders: first difference at {}",
                self.history.len(),
                first_difference(&played, &saved, "notices".into())
            ));
        }
        Ok(playback.world.observe())
    }
}

fn follows(recorded: Input<'_>, scripted: Option<Input<'_>>) -> Result<(), String> {
    let Some(scripted) = scripted else {
        return Err("missing order".into());
    };
    if recorded == scripted {
        return Ok(());
    }
    let expected = serde_json::to_value(recorded).unwrap();
    let actual = serde_json::to_value(scripted).unwrap();
    let field = first_difference(&expected, &actual, "step".into());
    Err(format!("{field}; got {actual}"))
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
