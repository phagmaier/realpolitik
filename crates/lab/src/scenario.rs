use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use session::{Committed, Halted, Input, Instruction, RivalTurn, Session, Standing};
use sim::{
    CityId, CityView, Event, Hex, Ledger, LinkChange, LinkId, MovePreview, Observation, Order,
    Refusal, Settlement, UnitId, WorldDefinition,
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
    Standing(Instruction),
    StandingOrders,
    Inspect { city: CityId },
    Observe,
    PreviewMove { unit: UnitId, path: Vec<Hex> },
    Reachable { unit: UnitId },
    PreviewLock { city: CityId, tile: Hex },
    PreviewRelease { city: CityId, tile: Hex },
    PreviewLink { link: LinkId, change: LinkChange },
    PreviewSettlement,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Accepted(Vec<Event>),
    Refused(String),
    StandingOrders(BTreeMap<UnitId, Standing>),
    Inspected(Box<CityView>),
    Observed(Box<Observation>),
    PreviewedMove(MovePreview),
    Reachable(Vec<MovePreview>),
    PreviewedCity(Box<CityView>),
    PreviewedCities(Vec<CityView>),
    Previewed(Settlement),
}

#[derive(Serialize)]
pub struct StepResult {
    step: Step,
    outcome: Outcome,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    halted: Vec<Halted>,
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
        play_inputs(&mut session, &self.steps);
        session
            .world()
            .explain_city(city)
            .map_err(|e| e.to_string())
    }

    pub fn trace(self, rules: &str) -> Result<Vec<RivalTurn>, String> {
        let mut session = Session::new(self.world, rules)?;
        session.start_trace();
        play_inputs(&mut session, &self.steps);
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
        session.check_script(&self.world, self.steps.iter().filter_map(input), true)
    }

    pub fn resume(self, session: &mut Session) -> Result<Vec<StepResult>, String> {
        let mut steps = self.steps.iter();
        session.check_script(&self.world, steps.by_ref().filter_map(input), false)?;
        let consumed = self.steps.len() - steps.len();
        perform(session, self.steps.into_iter().skip(consumed), None)
    }
}

fn play_inputs(session: &mut Session, steps: &[Step]) {
    for step in steps.iter().filter(|step| input(step).is_some()) {
        let _ = perform_step(session, step);
    }
}

fn input(step: &Step) -> Option<Input<'_>> {
    match step {
        Step::Order(order) => Some(Input::Order(order)),
        Step::Standing(instruction) => Some(Input::Standing(instruction)),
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
        let (outcome, halted) = perform_step(session, &step)
            .unwrap_or_else(|reason| (Outcome::Refused(reason.to_string()), Vec::new()));
        results.push(StepResult {
            step,
            outcome,
            halted,
        });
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

fn perform_step(session: &mut Session, step: &Step) -> Result<(Outcome, Vec<Halted>), Refusal> {
    let world = session.world();
    let outcome = match step {
        Step::Order(order) => return Ok(accepted(session.play(world.map().actor, order)?)),
        Step::Standing(instruction) => return Ok(accepted(session.instruct(*instruction)?)),
        Step::StandingOrders => Outcome::StandingOrders(session.standing().clone()),
        Step::Inspect { city } => Outcome::Inspected(Box::new(world.inspect_city(*city)?)),
        Step::Observe => Outcome::Observed(Box::new(world.observe())),
        Step::PreviewMove { unit, path } => {
            Outcome::PreviewedMove(world.map().preview_move(*unit, path)?)
        }
        Step::Reachable { unit } => Outcome::Reachable(world.map().reachable(*unit)?),
        Step::PreviewLock { city, tile } => {
            let (seen, city) = (world.observe(), world.inspect_city(*city)?);
            let preview = seen.preview_lock(world.rulebook(), &city, *tile)?;
            Outcome::PreviewedCity(Box::new(preview))
        }
        Step::PreviewRelease { city, tile } => {
            let (seen, city) = (world.observe(), world.inspect_city(*city)?);
            let preview = seen.preview_release(world.rulebook(), &city, *tile)?;
            Outcome::PreviewedCity(Box::new(preview))
        }
        Step::PreviewLink { link, change } => Outcome::PreviewedCities(
            world
                .observe()
                .preview_link(world.rulebook(), *link, *change)?,
        ),
        Step::PreviewSettlement => Outcome::Previewed(world.preview_settlement()),
    };
    Ok((outcome, Vec::new()))
}

fn accepted(committed: Committed) -> (Outcome, Vec<Halted>) {
    if let Some(error) = committed.autosave_error {
        eprintln!("turn committed, autosave failed: {error}");
    }
    (Outcome::Accepted(committed.events), committed.halted)
}
