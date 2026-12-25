mod computer;
mod replay;
mod save;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub use computer::RivalTurn;
use replay::Record;
use rivals::Memory;
use sim::{ActorId, Content, Event, Order, Refusal, World, WorldDefinition};

pub struct Session {
    initial: WorldDefinition,
    content_id: u64,
    world: World,
    history: Vec<Record>,
    memories: BTreeMap<ActorId, Memory>,
    autosave: Option<PathBuf>,
    trace: Option<Vec<RivalTurn>>,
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
            memories: computer::seats(&initial)
                .map(|actor| (actor, Memory::default()))
                .collect(),
            initial,
            content_id: sim::fingerprint(&rules),
            world,
            history: Vec::new(),
            autosave: None,
            trace: None,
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
        let mut events = self.record(actor, order)?;
        while self.memories.contains_key(&self.world.map().actor) {
            events.pop();
            events.push(self.play_computer_turn());
        }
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

    fn record(&mut self, actor: ActorId, order: &Order) -> Result<Vec<Event>, Refusal> {
        let round = self.world.round();
        let outcome = self.advance(actor, order);
        self.history
            .push(Record::new(round, actor, order, &outcome, &self.world));
        outcome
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
