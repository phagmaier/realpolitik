mod campaign;
mod computer;
mod notices;
mod replay;
mod save;
mod standing;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub use campaign::campaign;
pub use computer::RivalTurn;
use notices::Journal;
pub use notices::{News, Notice, Travel};
pub use replay::Input;
use replay::{Instructed, Record};
use rivals::Memory;
pub use rivals::sites_worth_settling;
pub use save::replace_file;
use sim::{ActorId, Content, Event, Hex, Order, Refusal, UnitId, World, WorldDefinition};
pub use standing::{Halted, Instruction, Standing};

pub struct Session {
    initial: WorldDefinition,
    content_id: u64,
    world: World,
    journal: Journal,
    history: Vec<Record>,
    memories: BTreeMap<ActorId, Memory>,
    standing: BTreeMap<UnitId, Standing>,
    detours: BTreeMap<UnitId, BTreeSet<Hex>>,
    instructions: Vec<Instructed>,
    autosave: Option<PathBuf>,
    trace: Option<Vec<RivalTurn>>,
}

#[derive(Debug, Default)]
pub struct Committed {
    pub events: Vec<Event>,
    pub travel: Vec<Travel>,
    pub halted: Vec<Halted>,
    pub autosave_error: Option<String>,
}

impl Session {
    pub fn new(initial: WorldDefinition, rules: &str) -> Result<Self, String> {
        let world = World::new(&initial, content(rules)?).map_err(|e| format!("world.{e}"))?;
        Ok(Self {
            memories: initial
                .computer_seats()
                .map(|actor| (actor, Memory::default()))
                .collect(),
            initial,
            content_id: sim::fingerprint(&rules),
            journal: Journal::new(&world),
            world,
            history: Vec::new(),
            standing: BTreeMap::new(),
            detours: BTreeMap::new(),
            instructions: Vec::new(),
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
        let mut travel = Vec::new();
        let mut events = self.give(actor, order, &mut travel)?;
        while self.memories.contains_key(&self.world.map().actor) {
            events.pop();
            events.push(self.play_computer_turn(&mut travel));
        }
        let mut committed = Committed {
            events,
            travel,
            ..Committed::default()
        };
        if self.world.round() != round {
            self.continue_standing(&mut committed);
            committed.autosave_error = self
                .autosave
                .as_ref()
                .and_then(|path| self.save(path).err());
        }
        Ok(committed)
    }

    fn give(
        &mut self,
        actor: ActorId,
        order: &Order,
        travel: &mut Vec<Travel>,
    ) -> Result<Vec<Event>, Refusal> {
        let by_human = self.human_turn();
        let mut events = self.record(actor, order, false, travel)?;
        if by_human {
            if let Some(unit) = standing::commanded_unit(order) {
                self.dismiss(unit);
            }
            if let Some(Event::TurnEnded { unresolved, .. }) = events.first_mut() {
                self.leave_out_standing(unresolved);
            }
        }
        Ok(events)
    }

    fn record(
        &mut self,
        actor: ActorId,
        order: &Order,
        from_standing: bool,
        travel: &mut Vec<Travel>,
    ) -> Result<Vec<Event>, Refusal> {
        let round = self.world.round();
        let outcome = self.advance(actor, order, travel);
        let record = Record::new(round, actor, order, from_standing, &outcome, &self.world);
        self.history.push(record);
        outcome
    }

    fn advance(
        &mut self,
        actor: ActorId,
        order: &Order,
        travel: &mut Vec<Travel>,
    ) -> Result<Vec<Event>, Refusal> {
        if actor != self.world.map().actor {
            return Err(Refusal::NotYourTurn);
        }
        let mut events = self.journal.apply(&mut self.world, order, travel)?;
        if matches!(order, Order::EndTurn) {
            let mut next = self.world.seat() + 1;
            let mut round = self.world.round();
            if next == self.initial.seats().count() {
                next = 0;
                round += 1;
            }
            let settlement = self.world.begin_turn(next, round);
            if next == 0
                && let Some(gone) = settlement.payment.disbanded
            {
                self.dismiss(gone.id);
            }
            self.journal.open(&self.world, Some(&settlement));
            events.push(Event::Settled(settlement));
        }
        Ok(events)
    }
}

fn content(rules: &str) -> Result<Content, String> {
    Content::load(rules).map_err(|e| format!("rules content: {e}"))
}
