mod replay;
mod save;

use std::path::{Path, PathBuf};

use replay::Record;
use sim::{ActorId, Content, Event, Order, Refusal, World, WorldDefinition};

pub struct Session {
    initial: WorldDefinition,
    content_id: u64,
    world: World,
    history: Vec<Record>,
    autosave: Option<PathBuf>,
}

#[derive(Debug)]
pub struct Committed {
    pub events: Vec<Event>,
    pub autosave_error: Option<String>,
}

impl Session {
    pub fn new(initial: WorldDefinition, rules: &str) -> Result<Self, String> {
        let world = World::new(&initial, content(rules)?).map_err(|e| format!("world.{e}"))?;
        Ok(Self {
            initial,
            content_id: sim::fingerprint(&rules),
            world,
            history: Vec::new(),
            autosave: None,
        })
    }

    pub fn world(&self) -> &World {
        &self.world
    }

    pub fn human_turn(&self) -> bool {
        self.world.seat() == 0
    }

    pub fn enable_autosave(&mut self, path: &Path) -> Result<(), String> {
        self.save(path)?;
        self.autosave = Some(path.to_owned());
        Ok(())
    }

    pub fn play(&mut self, actor: ActorId, order: &Order) -> Result<Committed, Refusal> {
        let round = self.world.round();
        let outcome = self.advance(actor, order);
        self.history
            .push(Record::new(round, actor, order, &outcome, &self.world));
        let events = outcome?;
        let autosave_error = if self.world.round() != round {
            self.autosave
                .as_ref()
                .and_then(|path| self.save(path).err())
        } else {
            None
        };
        Ok(Committed {
            events,
            autosave_error,
        })
    }

    fn advance(&mut self, actor: ActorId, order: &Order) -> Result<Vec<Event>, Refusal> {
        if actor != self.world.map().actor {
            return Err(Refusal::NotYourTurn);
        }
        let mut events = self.world.apply(order)?;
        if matches!(order, Order::EndTurn) {
            let mut next = self.world.seat() + 1;
            let mut round = self.world.round();
            if next > self.initial.rivals.len() {
                next = 0;
                round += 1;
            }
            events.push(Event::Settled(self.world.begin_turn(next, round)));
        }
        Ok(events)
    }
}

fn content(rules: &str) -> Result<Content, String> {
    Content::load(rules).map_err(|e| format!("rules content: {e}"))
}
