use serde::{Deserialize, Serialize};
use sim::{CityId, CityView, Event, Order, Refusal, Settlement, World, WorldDefinition};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScenarioDefinition {
    world: WorldDefinition,
    steps: Vec<Step>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Step {
    Order(Order),
    Inspect { city: CityId },
    PreviewSettlement,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Accepted(Vec<Event>),
    Refused(String),
    Inspected(CityView),
    Previewed(Settlement),
}

#[derive(Serialize)]
pub struct StepResult {
    step: Step,
    outcome: Outcome,
}

pub struct Scenario {
    world: World,
    steps: Vec<Step>,
}

impl Scenario {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut json = serde_json::Deserializer::from_str(text);
        let definition: ScenarioDefinition =
            serde_path_to_error::deserialize(&mut json).map_err(|error| error.to_string())?;
        json.end().map_err(|error| error.to_string())?;
        let world = World::new(definition.world).map_err(|invalid| format!("world.{invalid}"))?;
        Ok(Scenario {
            world,
            steps: definition.steps,
        })
    }

    pub fn run(self) -> Vec<StepResult> {
        let Scenario { mut world, steps } = self;
        steps
            .into_iter()
            .map(|step| {
                let outcome = perform(&mut world, &step)
                    .unwrap_or_else(|refusal| Outcome::Refused(refusal.to_string()));
                StepResult { step, outcome }
            })
            .collect()
    }
}

fn perform(world: &mut World, step: &Step) -> Result<Outcome, Refusal> {
    match step {
        Step::Order(order) => world.apply(order).map(Outcome::Accepted),
        Step::Inspect { city } => world.inspect_city(*city).map(Outcome::Inspected),
        Step::PreviewSettlement => Ok(Outcome::Previewed(world.preview_settlement())),
    }
}
