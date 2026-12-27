use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, OnceLock};

use session::{Committed, Instruction, Notice, Session, Standing};
use sim::{
    ActorId, Cause, CityId, CityView, Hex, Observation, Order, Payment, Refusal, Remedy, Rulebook,
    Unit, UnitId, Unresolved,
};

use crate::saves::{self, AutosaveSlot};
use crate::wording;

pub const SHIPPED_RULES: &str = include_str!("../../../content/rules.json");
const NO_GAME: &str = "No game is open.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Play(Order),
    Instruct(Instruction),
    Save(PathBuf),
    Load(PathBuf),
    Start { seed: u64 },
}

pub(crate) enum Outcome {
    Played(Committed),
    Refused(Refusal),
    Saved(PathBuf),
    Loaded(PathBuf),
    Started,
    Failed(String),
}

pub(crate) struct Reply {
    pub(crate) view: Option<Arc<View>>,
    pub(crate) outcome: Outcome,
    pub(crate) notices: Vec<Notice>,
}

type Remedies = BTreeMap<Cause, Vec<Remedy>>;

pub struct View {
    pub observation: Observation,
    pub next_payment: Box<Payment>,
    pub unresolved: Vec<Unresolved>,
    pub standing: BTreeMap<UnitId, Standing>,
    pub detours: BTreeMap<UnitId, BTreeSet<Hex>>,
    pub book: Arc<Rulebook>,
    pub seed: u64,
    remedies: BTreeMap<CityId, OnceLock<Remedies>>,
}

impl View {
    fn of(Game { session, book }: &Game) -> Arc<Self> {
        let observation = session.world().observe();
        let cities = observation.cities.iter();
        Arc::new(Self {
            remedies: cities.map(|city| (city.city, OnceLock::new())).collect(),
            observation,
            next_payment: session.world().preview_settlement().payment,
            unresolved: session.unresolved_decisions(),
            standing: session.standing().clone(),
            detours: session.detours().clone(),
            book: book.clone(),
            seed: session.seed(),
        })
    }

    pub fn city(&self, id: CityId) -> Option<&CityView> {
        self.observation.cities.iter().find(|city| city.city == id)
    }

    pub(crate) fn remedies(&self, city: &CityView) -> &Remedies {
        self.remedies[&city.city].get_or_init(|| self.observation.remedies(&self.book, city))
    }

    pub fn is_city_state(&self, id: ActorId) -> bool {
        self.observation.city_states.contains_key(&id)
    }

    pub fn name_of(&self, id: ActorId) -> &str {
        let seen = &self.observation;
        let empire = seen.civilizations.get(&id);
        let empire = empire.and_then(|id| self.book.civilization_name(id));
        let city_state = || {
            let identity = seen.city_states.get(&id)?;
            self.book.city_state_name(identity)
        };
        empire.or_else(city_state).unwrap_or("Unknown empire")
    }

    pub fn unit(&self, id: UnitId) -> Option<&Unit> {
        self.observation.map.unit(id)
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

struct Game {
    session: Session,
    book: Arc<Rulebook>,
}

impl Game {
    fn of(session: Session) -> Self {
        let book = Arc::new(session.world().rulebook().clone());
        Self { session, book }
    }
}

pub struct Desk {
    game: Option<Game>,
    rules: String,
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
        rules: String,
        folder: Option<PathBuf>,
        wake: Box<dyn Fn() + Send>,
    ) -> (Self, Link) {
        let (command_sender, commands) = mpsc::channel();
        let (replies, reply_receiver) = mpsc::channel();
        let desk = Self {
            game: None,
            rules,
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
        (desk, link)
    }

    pub fn session(&self) -> Option<&Session> {
        self.game.as_ref().map(|game| &game.session)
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

    pub fn start(&mut self, session: Session) {
        self.game = Some(Game::of(session));
        self.autosaving = false;
        self.reply(Outcome::Started, 0);
    }

    fn load(&mut self, path: &Path) -> Result<(), String> {
        match &mut self.game {
            Some(game) => {
                game.session.restore(path, &self.rules)?;
                game.book = Arc::new(game.session.world().rulebook().clone());
            }
            None => self.game = Some(Game::of(Session::load(path, &self.rules)?)),
        }
        self.loaded = Some(path.to_owned());
        self.autosaving = false;
        Ok(())
    }

    fn answer(&mut self, command: Command) {
        match command {
            Command::Start { seed } => match Session::campaign(&self.rules, seed) {
                Ok(session) => self.start(session),
                Err(problem) => {
                    let (lead, problem) = (self.not("started"), wording::capitalized(&problem));
                    self.fail(format!("{lead} {problem}"));
                }
            },
            Command::Load(path) => match self.load(&path) {
                Ok(()) => self.reply(Outcome::Loaded(path), 0),
                Err(problem) => {
                    let lead = self.not("loaded");
                    self.fail(format!("{lead} {}: {problem}", path.display()));
                }
            },
            Command::Save(path) => {
                let saved = self.game.as_ref().map(|game| game.session.save(&path));
                match saved {
                    Some(Ok(())) => self.reply(Outcome::Saved(path), usize::MAX),
                    Some(Err(problem)) => self.fail(format!("Not saved. {problem}")),
                    None => self.fail(NO_GAME.into()),
                }
            }
            Command::Play(order) => self.change(|desk| desk.play(&order)),
            Command::Instruct(instruction) => self.change(|desk| {
                let game = desk.game.as_mut()?;
                Some(outcome_of(game.session.instruct(instruction)))
            }),
        }
    }

    fn not(&self, done: &str) -> String {
        match self.game {
            Some(_) => format!("Not {done}, so your game is unchanged."),
            None => format!("Not {done}."),
        }
    }

    fn fail(&mut self, problem: String) {
        self.reply(Outcome::Failed(problem), usize::MAX);
    }

    fn change(&mut self, change: impl FnOnce(&mut Self) -> Option<Outcome>) {
        let already_told = self.session().map_or(0, |it| it.notices().len());
        match change(self) {
            Some(outcome) => self.reply(outcome, already_told),
            None => self.fail(NO_GAME.into()),
        }
    }

    fn reply(&mut self, outcome: Outcome, already_told: usize) {
        let notices = self.session().map_or(&[][..], Session::notices);
        let _ = self.replies.send(Reply {
            view: self.game.as_ref().map(View::of),
            outcome,
            notices: notices.iter().skip(already_told).cloned().collect(),
        });
        (self.wake)();
    }

    fn start_autosaving(&mut self) -> Result<(), String> {
        let (Some(folder), Some(game)) = (&self.folder, &mut self.game) else {
            return Ok(());
        };
        let slot = saves::claim_autosave(folder, self.loaded.as_deref())?;
        game.session.enable_autosave(&slot.path)?;
        self.slot = Some(slot);
        self.autosaving = true;
        Ok(())
    }

    fn play(&mut self, order: &Order) -> Option<Outcome> {
        let autosave_problem = match order {
            Order::EndTurn if !self.autosaving => self.start_autosaving().err(),
            _ => None,
        };
        let session = &mut self.game.as_mut()?.session;
        let actor = session.world().map().actor;
        let result = session.play(actor, order);
        Some(outcome_of(result.map(|committed| Committed {
            autosave_error: committed.autosave_error.or(autosave_problem),
            ..committed
        })))
    }
}

fn outcome_of(result: Result<Committed, Refusal>) -> Outcome {
    match result {
        Ok(committed) => Outcome::Played(committed),
        Err(refusal) => Outcome::Refused(refusal),
    }
}
