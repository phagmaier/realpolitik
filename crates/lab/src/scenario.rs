use serde::{Deserialize, Serialize};
use session::{RivalTurn, Session};
use sim::{
    CityId, CityView, Event, Hex, Ledger, MovePreview, Observation, Order, Refusal, Settlement,
    UnitId, WorldDefinition,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    world: WorldDefinition,
    steps: Vec<Step>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Step {
    Order(Order),
    Inspect { city: CityId },
    Observe,
    PreviewMove { unit: UnitId, path: Vec<Hex> },
    Reachable { unit: UnitId },
    PreviewSettlement,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Accepted(Vec<Event>),
    Refused(String),
    Inspected(Box<CityView>),
    Observed(Box<Observation>),
    PreviewedMove(MovePreview),
    Reachable(Vec<MovePreview>),
    Previewed(Settlement),
}

#[derive(Serialize)]
pub struct StepResult {
    step: Step,
    outcome: Outcome,
}

impl Scenario {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut json = serde_json::Deserializer::from_str(text);
        let scenario =
            serde_path_to_error::deserialize(&mut json).map_err(|error| error.to_string())?;
        json.end().map_err(|error| error.to_string())?;
        Ok(scenario)
    }

    pub fn explain(self, city: CityId, rules: &str) -> Result<Ledger, String> {
        let mut session = Session::new(self.world, rules)?;
        play_orders(&mut session, self.steps);
        session
            .world()
            .explain_city(city)
            .map_err(|e| e.to_string())
    }

    pub fn trace(self, rules: &str) -> Result<Vec<RivalTurn>, String> {
        let mut session = Session::new(self.world, rules)?;
        session.start_trace();
        play_orders(&mut session, self.steps);
        Ok(session.take_trace())
    }

    pub fn run(
        self,
        rules: &str,
        until: Option<u32>,
        autosave: Option<&std::path::Path>,
    ) -> Result<(Session, Vec<StepResult>), String> {
        let mut session = Session::new(self.world, rules)?;
        if let Some(path) = autosave {
            session.enable_autosave(path)?;
        }
        let results = perform(&mut session, self.steps, until)?;
        Ok((session, results))
    }

    pub fn check(&self, session: &Session) -> Result<(), String> {
        session.check_script(&self.world, self.steps.iter().filter_map(order), true)
    }

    pub fn resume(self, session: &mut Session) -> Result<Vec<StepResult>, String> {
        let mut steps = self.steps.iter();
        session.check_script(&self.world, steps.by_ref().filter_map(order), false)?;
        let consumed = self.steps.len() - steps.len();
        perform(session, self.steps.into_iter().skip(consumed), None)
    }
}

fn play_orders(session: &mut Session, steps: Vec<Step>) {
    for order in steps.iter().filter_map(order) {
        let _ = session.play(session.world().map().actor, order);
    }
}

fn order(step: &Step) -> Option<&Order> {
    match step {
        Step::Order(order) => Some(order),
        _ => None,
    }
}

fn perform(
    session: &mut Session,
    steps: impl IntoIterator<Item = Step>,
    until: Option<u32>,
) -> Result<Vec<StepResult>, String> {
    let mut results = Vec::new();
    for step in steps {
        if until == Some(session.world().round()) && session.human_turn() {
            break;
        }
        let outcome = perform_step(session, &step)
            .unwrap_or_else(|reason| Outcome::Refused(reason.to_string()));
        results.push(StepResult { step, outcome });
    }
    if let Some(round) = until
        && (session.world().round() != round || !session.human_turn())
    {
        return Err(format!(
            "scenario did not reach the human turn in round {round}"
        ));
    }
    Ok(results)
}

fn perform_step(session: &mut Session, step: &Step) -> Result<Outcome, Refusal> {
    let world = session.world();
    match step {
        Step::Order(order) => {
            let committed = session.play(world.map().actor, order)?;
            if let Some(error) = committed.autosave_error {
                eprintln!("turn committed, autosave failed: {error}");
            }
            Ok(Outcome::Accepted(committed.events))
        }
        Step::Inspect { city } => Ok(Outcome::Inspected(Box::new(world.inspect_city(*city)?))),
        Step::Observe => Ok(Outcome::Observed(Box::new(world.observe()))),
        Step::PreviewMove { unit, path } => world
            .map()
            .preview_move(*unit, path)
            .map(Outcome::PreviewedMove),
        Step::Reachable { unit } => world.map().reachable(*unit).map(Outcome::Reachable),
        Step::PreviewSettlement => Ok(Outcome::Previewed(world.preview_settlement())),
    }
}
