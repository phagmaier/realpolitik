use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};

use serde::Deserialize;
use session::Session;
use sim::{
    CityId, CityView, Event, Observation, Order, Refusal, Rulebook, Unit, UnitId, Unresolved,
    WorldDefinition,
};

use crate::saves::{self, AutosaveSlot};

const RULES: &str = include_str!("../../../content/rules.json");
const OPENING: &str = include_str!("../../../scenarios/rival.json");

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Play(Order),
    Save(PathBuf),
    Load(PathBuf),
}

pub(crate) enum Outcome {
    Played {
        events: Vec<Event>,
        autosave_error: Option<String>,
    },
    Refused(Refusal),
    Saved(PathBuf),
    Loaded(PathBuf),
    Failed(String),
}

pub(crate) struct Reply {
    pub(crate) view: Arc<View>,
    pub(crate) outcome: Outcome,
}

pub struct View {
    pub observation: Observation,
    pub unresolved: Vec<Unresolved>,
    pub book: Arc<Rulebook>,
}

impl View {
    fn of(session: &Session, book: Arc<Rulebook>) -> Arc<Self> {
        Arc::new(Self {
            observation: session.world().observe(),
            unresolved: session.world().unresolved_decisions(),
            book,
        })
    }

    pub fn city(&self, id: CityId) -> Option<&CityView> {
        self.observation.cities.iter().find(|city| city.city == id)
    }

    pub fn unit(&self, id: UnitId) -> Option<&Unit> {
        self.observation.map.units.iter().find(|unit| unit.id == id)
    }
}

pub(crate) struct Link {
    commands: Sender<Command>,
    replies: Receiver<Reply>,
}

impl Link {
    pub(crate) fn send(&self, command: Command) -> bool {
        self.commands.send(command).is_ok()
    }

    pub(crate) fn receive(&self) -> Result<Option<Reply>, String> {
        match self.replies.try_recv() {
            Ok(reply) => Ok(Some(reply)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => {
                Err("The game stopped unexpectedly. Restart it and load your last save.".into())
            }
        }
    }
}

pub struct Desk {
    session: Session,
    book: Arc<Rulebook>,
    folder: Option<PathBuf>,
    loaded: Option<PathBuf>,
    slot: Option<AutosaveSlot>,
    autosaving: bool,
    commands: Receiver<Command>,
    replies: Sender<Reply>,
    wake: Box<dyn Fn() + Send>,
}

impl Desk {
    pub(crate) fn open(
        folder: Option<PathBuf>,
        wake: Box<dyn Fn() + Send>,
    ) -> Result<(Self, Link, Arc<View>), String> {
        #[derive(Deserialize)]
        struct Scenario {
            world: WorldDefinition,
        }

        let scenario: Scenario =
            serde_json::from_str(OPENING).map_err(|e| format!("opening scenario: {e}"))?;
        let session = Session::new(scenario.world, RULES)?;
        let book = Arc::new(session.world().rulebook().clone());
        let view = View::of(&session, book.clone());
        let (command_sender, commands) = mpsc::channel();
        let (replies, reply_receiver) = mpsc::channel();
        let desk = Self {
            session,
            book,
            folder,
            loaded: None,
            slot: None,
            autosaving: false,
            commands,
            replies,
            wake,
        };
        let link = Link {
            commands: command_sender,
            replies: reply_receiver,
        };
        Ok((desk, link, view))
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    pub fn serve(mut self) {
        while let Ok(command) = self.commands.recv() {
            self.answer(command);
        }
    }

    pub fn answer_waiting(&mut self) -> Vec<Command> {
        let waiting: Vec<_> = self.commands.try_iter().collect();
        for command in &waiting {
            self.answer(command.clone());
        }
        waiting
    }

    fn answer(&mut self, command: Command) {
        let outcome = match command {
            Command::Play(order) => self.play(&order),
            Command::Save(path) => match self.session.save(&path) {
                Ok(()) => Outcome::Saved(path),
                Err(problem) => Outcome::Failed(format!("Not saved. {problem}")),
            },
            Command::Load(path) => match self.session.restore(&path, RULES) {
                Ok(()) => {
                    self.book = Arc::new(self.session.world().rulebook().clone());
                    self.loaded = Some(path.clone());
                    self.autosaving = false;
                    Outcome::Loaded(path)
                }
                Err(problem) => Outcome::Failed(format!(
                    "Not loaded, so your game is unchanged. {}: {problem}",
                    path.display()
                )),
            },
        };
        let view = View::of(&self.session, self.book.clone());
        let _ = self.replies.send(Reply { view, outcome });
        (self.wake)();
    }

    fn start_autosaving(&mut self) -> Result<(), String> {
        let Some(folder) = &self.folder else {
            return Ok(());
        };
        let slot = saves::claim_autosave(folder, self.loaded.as_deref())?;
        self.session.enable_autosave(&slot.path)?;
        self.slot = Some(slot);
        self.autosaving = true;
        Ok(())
    }

    fn play(&mut self, order: &Order) -> Outcome {
        let autosave_problem = match order {
            Order::EndTurn if !self.autosaving => self.start_autosaving().err(),
            _ => None,
        };
        let actor = self.session.world().map().actor;
        match self.session.play(actor, order) {
            Ok(committed) => Outcome::Played {
                events: committed.events,
                autosave_error: committed.autosave_error.or(autosave_problem),
            },
            Err(refusal) => Outcome::Refused(refusal),
        }
    }
}
