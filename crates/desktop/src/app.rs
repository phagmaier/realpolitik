use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{
    self, CentralPanel, Context, Event as Input, Key, Modifiers, MouseWheelUnit, PointerButton,
    Pos2, Rect, Response, Sense, Ui, Vec2, ViewportCommand, WidgetInfo, accesskit::Role, vec2,
};
use session::{Committed, Instruction, Notice, Standing};
use sim::{
    CityId, CityView, Event, Hex, Improvement, Journeys, MapSize, Moves, Order, Refusal,
    TileDefinition, Unit, UnitId, UnitKind, Yield,
};

use crate::alerts::{Alert, Log};
use crate::atlas::{self, Landscape, Motion, Scene};
use crate::camera::{self, Camera, Projection, Sheet};
use crate::citizens::Change;
use crate::decisions::{self, Place};
use crate::desk::{Command, Link, Outcome, Reply, View};
use crate::minimap::Minimap;
use crate::network::{self, Stretch, WayToJoin};
use crate::saves::{self, Saves};
use crate::settings::{Choices, Settings};
use crate::sites::{self, Weighed};
use crate::{screens, wording};

const PAN_STEP: f32 = 60.0;
const ZOOM_STEP: f32 = 1.2;
const LEAP: i32 = 10;
const REPLY_CHECK: Duration = Duration::from_millis(250);
const SECOND_PRESS: f64 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    Nothing,
    Unit(UnitId),
    City(CityId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Screen {
    Map,
    Log,
    Research,
    Saves,
    Settings,
    Guide(Page),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Page {
    Controls,
    Map,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pending {
    Order,
    Turn,
    Save,
    Load,
    Start,
}

#[derive(Clone, Debug)]
pub(crate) enum Action {
    Research { goal: String, after: bool },
    Enqueue(String),
    Unqueue(usize, String),
    Hurry(usize, String),
    Press(Hex),
    Step(i32, i32),
    Leap(i32, i32),
    Jump(Hex),
    MoveTo(Hex),
    Improve(Option<Improvement>),
    Found,
    Skip,
    Explore,
    Sleep,
    StopMoving,
    Work,
    WorkAsShown { locked: Vec<Hex> },
    Buy,
    Invest,
    InvestIn(CityId, String),
    BuyListed(usize),
    BuyUnit(CityId, String),
    Build(usize),
    Proceed,
    EndTurn,
    Visit(Place),
    Show(Screen),
    Close,
    Save(PathBuf),
    Load(PathBuf),
    Start(Option<u64>),
    QuickSave,
    QuickLoad,
    Explain(Topic),
    Choose(Choices),
    ToggleYields,
    ToggleConnections,
    ToggleMinimap,
    ToggleFullscreen,
    Center,
    Pan(Vec2),
    Zoom(f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Topic {
    Yield(Yield),
    Mood,
}

impl Action {
    fn only_looks(&self) -> bool {
        matches!(
            self,
            Self::Press(_)
                | Self::Step(..)
                | Self::Leap(..)
                | Self::Jump(_)
                | Self::Visit(_)
                | Self::Show(_)
                | Self::Close
                | Self::Explain(_)
                | Self::Choose(_)
                | Self::ToggleYields
                | Self::ToggleConnections
                | Self::ToggleMinimap
                | Self::ToggleFullscreen
                | Self::Center
                | Self::Pan(_)
                | Self::Zoom(_)
        )
    }
}

pub(crate) struct Walk {
    pub(crate) to: Hex,
    pub(crate) ways: Option<Journeys>,
}

struct Handled {
    unit: UnitId,
    at: f64,
}

pub struct App {
    pub(crate) view: Arc<View>,
    pub(crate) selection: Selection,
    pub(crate) screen: Screen,
    pub(crate) skipped: BTreeSet<UnitId>,
    pub(crate) alerts: Vec<Alert>,
    pub(crate) log: Log,
    motion: Motion,
    landscape: Landscape,
    moving_tokens: Vec<(UnitId, Pos2, f32)>,
    pressed_token: Option<UnitId>,
    notice: Option<String>,
    notice_drawn: bool,
    pub(crate) saves: Saves,
    pub(crate) settings: Settings,
    pub(crate) save_name: String,
    pub(crate) seed: String,
    pub(crate) explained: Option<Topic>,
    pub(crate) show_yields: bool,
    pub(crate) show_connections: bool,
    pub(crate) stretches: Vec<Stretch>,
    stretches_at: Option<Hex>,
    pub(crate) way_to_join: Option<WayToJoin>,
    pub(crate) cursor: Hex,
    pub(crate) hover: Option<Hex>,
    pub(crate) journeys: Option<Journeys>,
    pub(crate) walk: Option<Walk>,
    pub(crate) sites: Vec<Hex>,
    pub(crate) weighed: Option<Weighed>,
    minimap: Minimap,
    camera: Camera,
    map_area: Rect,
    pending: Option<Pending>,
    deferred: VecDeque<Action>,
    handled: Option<Handled>,
    now: f64,
    stopped: bool,
    link: Link,
    had_focus: bool,
    ordered_at: Hex,
    dragged_from: Option<Pos2>,
}

fn home(view: &View) -> Hex {
    let observation = &view.observation;
    let city = observation.cities.first().map(|city| city.at);
    let unit = observation.map.units.first().map(|unit| unit.at);
    city.or(unit).unwrap_or(Hex { column: 0, row: 0 })
}

impl App {
    pub(crate) fn begin(
        ctx: &Context,
        link: Link,
        saves: Saves,
        settings: Settings,
        view: Arc<View>,
        reply: Reply,
    ) -> Self {
        let start = home(&view);
        let mut app = Self {
            view,
            selection: Selection::Nothing,
            screen: Screen::Map,
            skipped: BTreeSet::new(),
            alerts: Vec::new(),
            log: Log::default(),
            motion: Motion::default(),
            landscape: Landscape::default(),
            moving_tokens: Vec::new(),
            pressed_token: None,
            notice: None,
            notice_drawn: false,
            saves,
            settings,
            save_name: String::new(),
            seed: String::new(),
            explained: None,
            show_yields: false,
            show_connections: false,
            stretches: Vec::new(),
            stretches_at: None,
            way_to_join: None,
            cursor: start,
            hover: None,
            journeys: None,
            walk: None,
            sites: Vec::new(),
            weighed: None,
            minimap: Minimap::default(),
            camera: Camera::at(start),
            map_area: Rect::ZERO,
            pending: None,
            deferred: VecDeque::new(),
            handled: None,
            now: ctx.time(),
            stopped: false,
            link,
            had_focus: false,
            ordered_at: start,
            dragged_from: None,
        };
        app.accept(reply);
        app
    }

    fn sit_down(&mut self, last_map: MapSize, notices: &[Notice]) {
        self.saves.refresh();
        self.save_name.clear();
        self.skipped.clear();
        self.alerts.clear();
        self.warn_if_saving_is_off();
        if let Some(problem) = self.settings.problem() {
            let alert = Alert::urgent(problem.to_owned(), Place::Settings);
            self.alerts.push(alert);
        }
        self.motion = Motion::default();
        self.log = Log::default();
        self.log.add(&self.view, notices);
        self.screen = Screen::Map;
        self.selection = Selection::Nothing;
        self.cursor = home(&self.view);
        if last_map == self.view.observation.map.size && self.map_area.is_positive() {
            self.camera.look_at(self.cursor, &self.sheet());
        } else {
            self.camera = Camera::at(self.cursor);
        }
    }

    fn warn_if_saving_is_off(&mut self) {
        if let Some(problem) = self.saves.problem() {
            let text = format!("Saving is off. {problem}");
            self.alerts.push(Alert::urgent(text, Place::Saves));
        }
    }

    pub fn view(&self) -> &View {
        &self.view
    }

    pub fn selection(&self) -> Selection {
        self.selection
    }

    pub fn cursor(&self) -> Hex {
        self.cursor
    }

    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    pub fn projection(&self) -> Projection {
        self.camera.project(&self.sheet())
    }

    fn sheet(&self) -> Sheet {
        Sheet {
            area: self.map_area,
            size: self.view.observation.map.size,
        }
    }

    pub fn is_waiting(&self) -> bool {
        self.pending.is_some()
    }

    pub(crate) fn accepts_orders(&self) -> bool {
        !self.stopped && !self.rivals_are_moving()
    }

    fn busy_with(&self) -> Option<&'static str> {
        match self.pending? {
            Pending::Order => None,
            Pending::Turn => Some("Rivals are moving. Try again on your turn."),
            Pending::Save => Some("The game is being saved. Try again in a moment."),
            Pending::Load => Some("A game is being loaded. Try again in a moment."),
            Pending::Start => Some("A new world is being made. Try again in a moment."),
        }
    }

    pub(crate) fn rivals_are_moving(&self) -> bool {
        self.pending == Some(Pending::Turn)
    }

    pub(crate) fn target(&self) -> Hex {
        self.hover.unwrap_or(self.cursor)
    }

    pub(crate) fn selected_unit(&self) -> Option<&Unit> {
        match self.selection {
            Selection::Unit(id) => self.view.unit(id),
            _ => None,
        }
    }

    pub(crate) fn selected_city(&self) -> Option<&CityView> {
        match self.selection {
            Selection::City(id) => self.view.city(id),
            _ => None,
        }
    }

    pub(crate) fn citizen_change(&self) -> Option<Change> {
        Change::at(self.cursor, self.selected_city()?, &self.view)
    }

    pub(crate) fn waiting(&self) -> Vec<Place> {
        decisions::waiting(&self.view, &self.skipped)
    }

    pub(crate) fn next_decision(&self) -> Option<Place> {
        let current = match (self.screen, self.selection) {
            (Screen::Research, _) => Some(Place::Research),
            (_, Selection::Unit(unit)) => Some(Place::Unit(unit)),
            (_, Selection::City(city)) => Some(Place::City(city)),
            (_, Selection::Nothing) => None,
        };
        decisions::following(&self.waiting(), current)
    }

    fn say(&mut self, text: impl Into<String>) {
        self.notice = Some(text.into());
        self.notice_drawn = false;
    }

    fn send(&mut self, command: Command) {
        if self.pending.is_some() || self.stopped {
            return;
        }
        let pending = match &command {
            Command::Play(Order::EndTurn) => Pending::Turn,
            Command::Play(_) | Command::Instruct(_) => Pending::Order,
            Command::Save(_) => Pending::Save,
            Command::Load(_) => Pending::Load,
            Command::Start { .. } => Pending::Start,
        };
        if self.notice_drawn {
            self.notice = None;
        }
        self.ordered_at = self.cursor;
        if self.link.send(command) {
            self.pending = Some(pending);
        }
    }

    fn receive(&mut self) {
        loop {
            match self.link.receive() {
                Ok(Some(reply)) => self.accept(reply),
                Ok(None) => return,
                Err(problem) => {
                    self.stopped = true;
                    self.pending = None;
                    self.deferred.clear();
                    self.say(problem);
                    return;
                }
            }
        }
    }

    fn accept(&mut self, reply: Reply) {
        let ended_turn = self.pending.take() == Some(Pending::Turn);
        let last_map = self.view.observation.map.size;
        if let Some(view) = reply.view {
            self.view = view;
        }
        let went_wrong = match &reply.outcome {
            Outcome::Refused(_) | Outcome::Failed(_) => true,
            Outcome::Played(Committed { events, halted, .. }) => {
                !halted.is_empty() || events.iter().any(|event| self.cut_short(event).is_some())
            }
            _ => false,
        };
        match reply.outcome {
            Outcome::Played(Committed {
                events,
                halted,
                travel,
                autosave_error,
            }) => {
                if ended_turn {
                    self.notice = None;
                    self.alerts.clear();
                    self.warn_if_saving_is_off();
                    self.skipped.clear();
                    self.log.quiet();
                } else {
                    self.follow(&events);
                    for halted in &halted {
                        let reason = wording::refusal(&halted.reason);
                        self.say(format!("Stopped. {reason}"));
                    }
                }
                self.log.add(&self.view, &reply.notices);
                self.motion.start(
                    self.now,
                    self.settings.choices().motion,
                    travel,
                    &reply.notices,
                );
                if let Some(problem) = autosave_error {
                    let text = format!("Autosave failed. {problem}");
                    self.alerts.insert(0, Alert::urgent(text, Place::Saves));
                }
            }
            Outcome::Refused(refusal) => self.say(wording::refusal(&refusal)),
            Outcome::Saved(path) => {
                self.saves.refresh();
                self.say(format!("Saved as {}.", saves::label(&path)));
            }
            Outcome::Loaded(path) => {
                self.sit_down(last_map, &reply.notices);
                self.log.quiet();
                self.say(format!("Loaded {}.", saves::label(&path)));
            }
            Outcome::Started => {
                self.sit_down(last_map, &reply.notices);
                self.seed.clear();
                self.notice = None;
                self.motion.start(
                    self.now,
                    self.settings.choices().motion,
                    Vec::new(),
                    &reply.notices,
                );
            }
            Outcome::Failed(problem) => self.say(problem),
        }
        if went_wrong {
            self.handled = None;
        }
        if went_wrong && !self.deferred.is_empty() {
            self.deferred.clear();
            let problem = self.notice.take().unwrap_or_default();
            self.say(format!("{problem} What you did next was not used."));
        }
        self.stretches.clear();
        self.stretches_at = None;
        let selection = self.selection;
        self.select(selection);
    }

    fn cut_short(&self, event: &Event) -> Option<Hex> {
        match *event {
            Event::Moved {
                unit,
                stopped_before,
                ..
            } if !self.view.standing.contains_key(&unit) => stopped_before,
            _ => None,
        }
    }

    fn follow(&mut self, events: &[Event]) {
        let place = |event: &Event| match *event {
            Event::Moved { at, .. } | Event::CityFounded { at, .. } => Some(at),
            _ => None,
        };
        if let Some(at) = events.iter().rev().find_map(place)
            && self.cursor == self.ordered_at
        {
            self.cursor = at;
        }
        for event in events {
            if let Some(blocked) = self.cut_short(event) {
                self.say(format!("Stopped: {blocked} could not be entered."));
            }
            if let Event::CityFounded { city, .. } = *event
                && matches!(self.selection, Selection::Unit(id) if self.view.unit(id).is_none())
            {
                self.selection = Selection::City(city);
            }
        }
    }

    fn select(&mut self, selection: Selection) {
        let exists = match selection {
            Selection::Nothing => true,
            Selection::Unit(id) => self.view.unit(id).is_some(),
            Selection::City(id) => self.view.city(id).is_some(),
        };
        self.selection = if exists {
            selection
        } else {
            Selection::Nothing
        };
        self.journeys = self
            .selected_unit()
            .map(|unit| self.view.observation.map.journeys(*unit));
        self.walk = self.selected_walk();
        self.sites = self.sites_to_mark();
        self.weighed = None;
        let isolated = self
            .selected_city()
            .filter(|city| city.connection.is_isolated());
        self.way_to_join = isolated.map(|city| WayToJoin::find(&self.view, city));
    }

    fn selected_settler(&self) -> Option<UnitId> {
        let unit = self.selected_unit()?;
        (unit.kind == UnitKind::Settler).then_some(unit.id)
    }

    fn sites_to_mark(&self) -> Vec<Hex> {
        let sites = self
            .selected_settler()
            .zip(self.journeys.as_ref())
            .map(|(settler, journeys)| sites::marked(&self.view, settler, journeys));
        sites.unwrap_or_default()
    }

    fn weigh_the_site(&mut self) {
        let settler = self.selected_settler();
        let at = settler.map(|_| self.target());
        if self.weighed.as_ref().map(|weighed| weighed.at) != at {
            self.weighed = settler
                .zip(at)
                .map(|(settler, at)| sites::weigh(&self.view, settler, at));
        }
    }

    fn follow_the_roads(&mut self) {
        let at = self.show_connections.then(|| self.target());
        if self.stretches_at != at {
            let nearby = std::mem::take(&mut self.stretches);
            let stretches = at.map(|at| network::stretches(&self.view, at, nearby));
            self.stretches = stretches.unwrap_or_default();
            self.stretches_at = at;
        }
    }

    fn press(&mut self, hex: Hex) {
        let first_press = self.cursor != hex;
        self.cursor = hex;
        self.notice = None;
        if let Some(city) = self.selected_city()
            && first_press
            && hex != city.at
            && hex.distance(city.at) <= u32::from(sim::WORK_RADIUS)
        {
            return;
        }
        let observation = &self.view.observation;
        let units = |ready: bool| {
            let units = observation.map.units.iter();
            units
                .filter(move |unit| unit.at == hex && (unit.movement > Moves::ZERO) == ready)
                .map(|unit| Selection::Unit(unit.id))
        };
        let city = observation.cities.iter().find(|city| city.at == hex);
        let here: Vec<_> = units(true)
            .chain(city.map(|city| Selection::City(city.city)))
            .chain(units(false))
            .collect();
        let next = here
            .iter()
            .position(|&selection| selection == self.selection)
            .map_or(0, |index| (index + 1) % here.len());
        self.select(here.get(next).copied().unwrap_or(Selection::Nothing));
    }

    fn move_to(&mut self, to: Hex) {
        self.cursor = to;
        let Some(&unit) = self.selected_unit() else {
            self.say("Select a unit to move first.");
            return;
        };
        let map = &self.view.observation.map;
        match map.journeys_to(unit, to, &BTreeSet::new()) {
            Err(refusal) => self.say(wording::refusal(&refusal)),
            Ok(journeys) if journeys.turns(to) == Some(0) => {
                self.skipped.remove(&unit.id);
                self.send(Command::Play(Order::Move {
                    unit: unit.id,
                    path: journeys.route(to),
                }));
                self.finish_with(unit.id);
            }
            Ok(_) => self.instruct(unit.id, Some(Standing::GoTo(to))),
        }
    }

    fn instruct(&mut self, unit: UnitId, order: Option<Standing>) {
        self.skipped.remove(&unit);
        self.send(Command::Instruct(Instruction { unit, order }));
        if order.is_some() {
            self.finish_with(unit);
        }
    }

    fn finish_with(&mut self, unit: UnitId) {
        self.handled = Some(Handled { unit, at: self.now });
    }

    fn stay_if_the_player_acts(&mut self, ctx: &Context) {
        let acts = |event: &Input| {
            matches!(
                event,
                Input::Key { pressed: true, .. } | Input::MouseWheel { .. } | Input::Zoom(_)
            )
        };
        if ctx.input(|input| input.pointer.any_down() || input.events.iter().any(acts)) {
            self.handled = None;
        }
    }

    fn move_on(&mut self, ctx: &Context) {
        if self.pending.is_some() {
            return;
        }
        let Some(Handled { unit, at }) = self.handled else {
            return;
        };
        let wait = at + SECOND_PRESS - self.now;
        if wait > 0.0 {
            ctx.request_repaint_after(Duration::from_secs_f64(wait));
            return;
        }
        self.handled = None;
        if self.settings.choices().move_on
            && !self.waiting().contains(&Place::Unit(unit))
            && let Some(next) = self.next_decision()
        {
            self.notice = None;
            if let Some(button) = ctx.memory(|memory| memory.focused()) {
                ctx.memory_mut(|memory| memory.surrender_focus(button));
            }
            self.visit(next);
        }
    }

    fn visit(&mut self, place: Place) {
        self.open_screen(match place {
            Place::Research => Screen::Research,
            Place::Saves => Screen::Saves,
            Place::Settings => Screen::Settings,
            _ => Screen::Map,
        });
        let (selection, at) = match place {
            Place::Unit(id) => (Selection::Unit(id), self.view.unit(id).map(|unit| unit.at)),
            Place::City(id) => (Selection::City(id), self.view.city(id).map(|city| city.at)),
            Place::Hex(at) => (Selection::Nothing, Some(at)),
            Place::Research | Place::Saves | Place::Settings => return,
        };
        self.select(selection);
        if let Some(at) = at {
            self.cursor = at;
            self.hover = None;
            self.camera.reveal(at, &self.sheet());
        }
    }

    fn step(&mut self, columns: i32, rows: i32) {
        let size = self.view.observation.map.size;
        let shifted = |from: u16, by: i32| u16::try_from(i32::from(from) + by).ok();
        let next = shifted(self.cursor.column, columns).zip(shifted(self.cursor.row, rows));
        if let Some((column, row)) = next
            && size.contains(Hex { column, row })
        {
            self.cursor = Hex { column, row };
            self.hover = None;
            self.camera.follow(self.cursor, &self.sheet());
        }
    }

    fn leap(&mut self, columns: i32, rows: i32) {
        let along = |from: u16, by: i32| i32::from(from) + by * LEAP;
        self.jump(camera::nearest(
            along(self.cursor.column, columns),
            along(self.cursor.row, rows),
            self.view.observation.map.size,
        ));
    }

    fn jump(&mut self, hex: Hex) {
        self.cursor = hex;
        self.hover = None;
        self.camera.look_at(hex, &self.sheet());
    }

    pub(crate) fn standing(&self) -> Option<Standing> {
        let unit = self.selected_unit()?;
        self.view.standing.get(&unit.id).copied()
    }

    fn selected_walk(&self) -> Option<Walk> {
        let Some(Standing::GoTo(to)) = self.standing() else {
            return None;
        };
        let unit = *self.selected_unit()?;
        let closed = self.view.detours.get(&unit.id);
        let map = &self.view.observation.map;
        let ways = map.journeys_to(unit, to, closed.unwrap_or(&BTreeSet::new()));
        Some(Walk {
            to,
            ways: ways.ok(),
        })
    }

    fn skip(&mut self) {
        let Some(&Unit { id, .. }) = self.selected_unit() else {
            return;
        };
        if self.standing().is_some() {
            self.say("This unit already has orders.");
        } else if !self.skipped.remove(&id) {
            self.skipped.insert(id);
            self.finish_with(id);
        }
    }

    fn sleep(&mut self) {
        let asleep = self.standing() == Some(Standing::Sleep);
        if let Some(&Unit { id, .. }) = self.selected_unit() {
            self.instruct(id, (!asleep).then_some(Standing::Sleep));
        }
    }

    fn explore(&mut self) {
        if let Some(&Unit { id, .. }) = self.selected_unit() {
            self.instruct(id, Some(Standing::Explore));
        }
    }

    fn stop_moving(&mut self) {
        if let Some(&Unit { id, .. }) = self.selected_unit()
            && let Some(Standing::GoTo(_) | Standing::Explore) = self.standing()
        {
            self.instruct(id, None);
        }
    }

    fn road(&self) -> Option<Improvement> {
        self.view.book.road()
    }

    pub(crate) fn improvements_on(&self, tile: &TileDefinition) -> Vec<Improvement> {
        let book = &self.view.book;
        let improvements = book.improvements();
        let mut offered: Vec<_> = improvements
            .filter(|&it| !book.only_on_deposit(it) || book.connects(it, tile))
            .collect();
        offered.sort_by_key(|&it| !book.connects(it, tile));
        offered
    }

    fn improve(&mut self, chosen: Option<Improvement>) {
        let Some(&Unit { id: worker, at, .. }) = self.selected_unit() else {
            return;
        };
        let seen = &self.view.observation;
        let offered = self.improvements_on(&seen.map.tiles[&at].tile).into_iter();
        let is_wanted = |improvement: &Improvement| match chosen {
            Some(chosen) => chosen == *improvement,
            None => !self.view.book.is_road(*improvement),
        };
        let mut plans: Vec<_> = offered
            .filter(is_wanted)
            .map(|improvement| {
                seen.preview_improvement(&self.view.book, worker, improvement)
                    .map(|_| improvement)
            })
            .collect();
        plans.sort_by_key(|plan| match plan {
            Ok(_) => 0,
            Err(Refusal::WrongTerrain(_)) => 2,
            Err(_) => 1,
        });
        match plans.first() {
            Some(&Ok(improvement)) => {
                self.send(Command::Play(Order::Improve {
                    worker,
                    improvement,
                }));
                self.finish_with(worker);
            }
            Some(Err(refusal)) => self.say(wording::refusal(refusal)),
            None => self.say("There is no improvement to build."),
        }
    }

    fn file(&mut self, path: Option<PathBuf>, command: impl FnOnce(PathBuf) -> Command) {
        match path {
            Some(path) => self.send(command(path)),
            None => self.say(self.saves.problem().unwrap_or_default().to_owned()),
        }
    }

    fn perform(&mut self, action: Action, ctx: &Context) {
        let in_flight = self.pending == Some(Pending::Order);
        if !self.deferred.is_empty() || in_flight && !action.only_looks() {
            let action = self.as_seen(action);
            self.deferred.push_back(action);
        } else if let Some(busy) = self.busy_with()
            && !action.only_looks()
        {
            self.say(busy);
        } else {
            self.carry_out(action, ctx);
        }
    }

    fn as_seen(&self, action: Action) -> Action {
        if let Action::Work = action {
            let locked = self.locked_tiles();
            return Action::WorkAsShown { locked };
        }
        if let Action::Invest = action
            && let Some((city, building)) = self.current_work()
        {
            return Action::InvestIn(city, building);
        }
        if let Action::BuyListed(index) = action
            && let Some((city, unit)) = self.listed_for_sale(index)
        {
            return Action::BuyUnit(city, unit);
        }
        if let Action::Build(index) = action
            && let Some(city) = self.selected_city()
            && let Some((product, None)) = screens::choices::options(&self.view, city).get(index)
        {
            return Action::Enqueue(product.id.to_owned());
        }
        action
    }

    fn current_work(&self) -> Option<(CityId, String)> {
        let city = self.selected_city()?;
        Some((city.city, city.queue.first()?.clone()))
    }

    fn listed_for_sale(&self, index: usize) -> Option<(CityId, String)> {
        let city = self.selected_city()?;
        let units = screens::choices::units_for_sale(&self.view, city);
        let unit = units.get(index)?;
        Some((city.city, unit.product.id.to_owned()))
    }

    fn invest(&mut self, work: Option<(CityId, String)>) {
        if let Some((city, building)) = work {
            self.send(Command::Play(Order::Invest { city, building }));
        } else if self.selected_city().is_some() {
            self.say(wording::ONLY_BUILDINGS_TAKE_GOLD);
        }
    }

    fn buy_unit(&mut self, unit: Option<(CityId, String)>) {
        if let Some((city, product)) = unit {
            self.send(Command::Play(Order::BuyUnit { city, product }));
        }
    }

    fn locked_tiles(&self) -> Vec<Hex> {
        let cities = self.view.observation.cities.iter();
        cities.flat_map(|city| city.locked_tiles.clone()).collect()
    }

    fn work(&mut self, locked: &[Hex]) {
        if let Selection::City(city) = self.selection {
            let tile = self.cursor;
            self.send(Command::Play(if locked.contains(&tile) {
                Order::ReleaseCitizen { city, tile }
            } else {
                Order::LockCitizen { city, tile }
            }));
        }
    }

    fn resume(&mut self, ctx: &Context) {
        while self.pending.is_none()
            && let Some(action) = self.deferred.pop_front()
        {
            self.carry_out(action, ctx);
            let hands_over = matches!(
                self.pending,
                Some(Pending::Turn | Pending::Load | Pending::Start)
            );
            if hands_over && !self.deferred.is_empty() {
                self.deferred.clear();
                if let Some(busy) = self.busy_with() {
                    self.say(busy);
                }
            }
        }
    }

    fn set_queue(&mut self, change: impl FnOnce(&View, &CityView) -> Option<Vec<String>>) {
        if let Some(city) = self.selected_city()
            && let Some(queue) = change(&self.view, city)
        {
            let city = city.city;
            self.send(Command::Play(Order::SetProduction { city, queue }));
        }
    }

    fn change_queued(
        &mut self,
        index: usize,
        id: &str,
        change: impl FnOnce(&mut Vec<String>, usize),
    ) {
        let queue = self.selected_city().map(|city| &city.queue);
        let is_there =
            |index: &usize| queue.is_some_and(|queue| queue.get(*index) == Some(&id.into()));
        let found = Some(index)
            .filter(is_there)
            .or_else(|| queue?.iter().position(|queued| queued == id));
        let Some(index) = found else {
            self.say(format!("{} is no longer queued here.", wording::title(id)));
            return;
        };
        self.set_queue(|_, city| {
            let mut queue = city.queue.clone();
            change(&mut queue, index);
            Some(queue)
        });
    }

    fn research(&mut self, goal: String, after: bool) {
        let current = &self.view.observation.research.queue;
        let kept = current.iter().filter(|_| after).cloned();
        let queue = kept.chain([goal]).collect();
        self.send(Command::Play(Order::SetResearch { queue }));
    }

    fn open_screen(&mut self, screen: Screen) {
        self.screen = screen;
        if screen == Screen::Saves {
            self.saves.refresh();
        }
        if screen == Screen::Log {
            self.log.page = 0;
        }
    }

    fn carry_out(&mut self, action: Action, ctx: &Context) {
        self.handled = None;
        match action {
            Action::Research { goal, after } => self.research(goal, after),
            Action::Enqueue(id) => {
                self.set_queue(|view, city| Some(screens::city::queue_with(view, city, &id)));
            }
            Action::Unqueue(index, id) => self.change_queued(index, &id, |queue, index| {
                queue.remove(index);
            }),
            Action::Hurry(index, id) => self.change_queued(index, &id, |queue, index| {
                queue[..=index].rotate_right(1);
            }),
            Action::Press(hex) => self.press(hex),
            Action::Step(columns, rows) => self.step(columns, rows),
            Action::Leap(columns, rows) => self.leap(columns, rows),
            Action::Jump(hex) => self.jump(hex),
            Action::MoveTo(hex) => self.move_to(hex),
            Action::Improve(chosen) => self.improve(chosen),
            Action::Found => {
                if let Selection::Unit(settler) = self.selection {
                    self.send(Command::Play(Order::FoundCity { settler }));
                }
            }
            Action::Skip => self.skip(),
            Action::Explore => self.explore(),
            Action::Sleep => self.sleep(),
            Action::StopMoving => self.stop_moving(),
            Action::Work => self.work(&self.locked_tiles()),
            Action::WorkAsShown { locked } => self.work(&locked),
            Action::Buy => {
                if let Selection::City(city) = self.selection {
                    let tile = self.cursor;
                    self.send(Command::Play(Order::BuyTile { city, tile }));
                }
            }
            Action::Invest => self.invest(self.current_work()),
            Action::InvestIn(city, building) => self.invest(Some((city, building))),
            Action::BuyListed(index) => self.buy_unit(self.listed_for_sale(index)),
            Action::BuyUnit(city, product) => self.buy_unit(Some((city, product))),
            Action::Build(index) => self.set_queue(|view, city| {
                let options = screens::choices::options(view, city);
                let (product, refusal) = options.get(index)?;
                let id = refusal.is_none().then_some(product.id)?;
                Some(screens::city::queue_with(view, city, id))
            }),
            Action::Proceed => match self.next_decision() {
                Some(place) => self.visit(place),
                None => self.carry_out(Action::EndTurn, ctx),
            },
            Action::EndTurn => {
                self.screen = Screen::Map;
                self.send(Command::Play(Order::EndTurn));
            }
            Action::Visit(place) => self.visit(place),
            Action::Show(screen) if self.screen == screen => self.open_screen(Screen::Map),
            Action::Show(screen) => self.open_screen(screen),
            Action::Close => {
                if self.screen != Screen::Map {
                    self.screen = Screen::Map;
                } else {
                    self.select(Selection::Nothing);
                }
            }
            Action::Save(path) => self.file(Some(path), Command::Save),
            Action::Load(path) => self.file(Some(path), Command::Load),
            Action::Start(seed) => {
                let seed = seed.unwrap_or_else(screens::setup::any_seed);
                self.send(Command::Start { seed });
            }
            Action::QuickSave => self.file(self.saves.quick(), Command::Save),
            Action::QuickLoad => self.file(self.saves.quick(), Command::Load),
            Action::Explain(topic) => {
                self.explained = (self.explained != Some(topic)).then_some(topic);
            }
            Action::Choose(choices) => {
                if choices.motion != self.settings.choices().motion {
                    self.motion = Motion::default();
                }
                self.settings.choose(choices);
            }
            Action::ToggleYields => self.show_yields = !self.show_yields,
            Action::ToggleConnections => self.show_connections = !self.show_connections,
            Action::ToggleMinimap => self.minimap.toggle(),
            Action::ToggleFullscreen => {
                let full = ctx.input(|input| input.viewport().fullscreen == Some(true));
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!full));
            }
            Action::Center => self.camera.look_at(self.cursor, &self.sheet()),
            Action::Pan(points) => self.camera.pan(points, &self.sheet()),
            Action::Zoom(factor) => {
                let at = self.projection().center_of(self.cursor);
                self.camera.zoom(factor, at, &self.sheet());
            }
        }
    }

    fn keyboard(&mut self, ctx: &Context) {
        if ctx.text_edit_focused() {
            return;
        }
        let presses = ctx.input(|input| {
            let presses = input.events.iter().filter_map(|event| match event {
                Input::Key {
                    key,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } => Some((*key, *modifiers, *repeat)),
                _ => None,
            });
            presses.collect::<Vec<_>>()
        });
        for (key, modifiers, repeat) in presses {
            if let Some(action) = self.shortcut(key, modifiers, repeat) {
                self.perform(action, ctx);
            }
        }
    }

    fn shortcut(&self, key: Key, modifiers: Modifiers, repeat: bool) -> Option<Action> {
        let on_the_map = self.screen == Screen::Map && !self.had_focus;
        let arrow = match key {
            Key::ArrowLeft => Some((-1, 0)),
            Key::ArrowRight => Some((1, 0)),
            Key::ArrowUp => Some((0, -1)),
            Key::ArrowDown => Some((0, 1)),
            _ => None,
        };
        let arrow = arrow.filter(|_| on_the_map);
        if modifiers.ctrl && !modifiers.alt && !modifiers.shift {
            return arrow.map(|(columns, rows)| Action::Leap(columns, rows));
        }
        if modifiers.ctrl || modifiers.alt || modifiers.command {
            return None;
        }
        if let Some((columns, rows)) = arrow {
            return Some(if modifiers.shift {
                Action::Pan(vec2(columns as f32, rows as f32) * -PAN_STEP)
            } else {
                Action::Step(columns, rows)
            });
        }
        match key {
            Key::Plus | Key::Equals => return Some(Action::Zoom(ZOOM_STEP)),
            Key::Minus => return Some(Action::Zoom(1.0 / ZOOM_STEP)),
            _ if repeat => return None,
            Key::Enter if !self.had_focus => {
                return Some(if modifiers.shift {
                    Action::EndTurn
                } else {
                    Action::Proceed
                });
            }
            Key::Escape if !self.had_focus => return Some(Action::Close),
            Key::F1 => {
                return Some(Action::Show(match self.screen {
                    Screen::Guide(Page::Controls) => Screen::Guide(Page::Map),
                    Screen::Guide(Page::Map) => Screen::Map,
                    _ => Screen::Guide(Page::Controls),
                }));
            }
            Key::F2 => return Some(Action::Show(Screen::Settings)),
            Key::F5 => return Some(Action::QuickSave),
            Key::F9 => return Some(Action::QuickLoad),
            Key::F10 => return Some(Action::Show(Screen::Saves)),
            Key::F11 => return Some(Action::ToggleFullscreen),
            Key::T => return Some(Action::Show(Screen::Research)),
            Key::L => return Some(Action::Show(Screen::Log)),
            Key::Y => return Some(Action::ToggleYields),
            Key::N => return Some(Action::ToggleConnections),
            _ => {}
        }
        if self.screen != Screen::Map {
            return None;
        }
        let option = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
        ]
        .iter()
        .position(|&number| number == key);
        let to_buy = screens::choices::BUY_KEYS;
        let to_buy = to_buy.iter().position(|&letter| letter == key);
        match key {
            Key::Space if !self.had_focus => Some(Action::Press(self.cursor)),
            Key::C => Some(Action::Center),
            Key::V => Some(Action::ToggleMinimap),
            Key::M => Some(Action::MoveTo(self.cursor)),
            Key::F => Some(Action::Found),
            Key::I => Some(Action::Improve(None)),
            Key::R => self.road().map(|road| Action::Improve(Some(road))),
            Key::S => Some(Action::Skip),
            Key::Z => Some(Action::Sleep),
            Key::E => Some(Action::Explore),
            Key::X => Some(Action::StopMoving),
            Key::W => Some(Action::Work),
            Key::B => Some(Action::Buy),
            Key::G => Some(Action::Invest),
            _ if to_buy.is_some() => to_buy.map(Action::BuyListed),
            _ => option.map(Action::Build),
        }
    }

    fn map(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let area = ui.available_rect_before_wrap();
        self.map_area = area;
        let response = ui.allocate_rect(area, Sense::CLICK | Sense::DRAG);
        response.widget_info(|| WidgetInfo::labeled(Role::Canvas, true, "Map"));
        self.pointer(ui, &response, actions);
        let mut moving = std::mem::take(&mut self.moving_tokens);
        let mut landscape = std::mem::take(&mut self.landscape);
        let unit = self.selected_unit();
        let scene = Scene {
            view: &self.view,
            motion: &self.motion,
            cursor: self.cursor,
            hover: self.hover,
            unit,
            journeys: self.journeys.as_ref(),
            city: self.selected_city(),
            citizen: self.citizen_change().and_then(|change| change.moves),
            skipped: &self.skipped,
            walk: self.walk.as_ref(),
            sites: &self.sites,
            show_yields: self.show_yields,
            show_connections: self.show_connections,
        };
        atlas::paint(
            &ui.painter_at(area),
            self.projection(),
            &scene,
            &mut landscape,
            &mut moving,
        );
        self.moving_tokens = moving;
        self.landscape = landscape;
        let place = self.projection();
        self.minimap
            .show(&self.view, &place, self.cursor, ui, actions);
        screens::alerts(self, ui, area, actions);
    }

    fn drag(&mut self, ui: &Ui, response: &Response) {
        let (pressed, now) =
            ui.input(|input| (input.pointer.press_origin(), input.pointer.latest_pos()));
        if response.drag_started() {
            self.dragged_from = pressed;
        }
        if let (Some(from), Some(to)) = (self.dragged_from, now) {
            self.camera.pan(to - from, &self.sheet());
            self.dragged_from = response.dragged().then_some(to);
        }
    }

    fn pointer(&mut self, ui: &Ui, response: &Response, actions: &mut Vec<Action>) {
        let size = self.view.observation.map.size;
        self.drag(ui, response);
        if let Some(at) = response.hover_pos() {
            let sheet = self.sheet();
            let wheel = ui.input(|input| {
                let deltas = input.events.iter().filter_map(|event| match event {
                    Input::MouseWheel {
                        unit,
                        delta,
                        modifiers,
                        ..
                    } if !modifiers.ctrl => Some((*unit, *delta)),
                    _ => None,
                });
                deltas.collect::<Vec<_>>()
            });
            for (unit, delta) in wheel {
                match unit {
                    MouseWheelUnit::Point => self.camera.pan(delta, &sheet),
                    MouseWheelUnit::Line | MouseWheelUnit::Page => {
                        self.camera.zoom(ZOOM_STEP.powf(delta.y), at, &sheet);
                    }
                }
            }
            let pinch = ui.input(egui::InputState::zoom_delta);
            if pinch != 1.0 {
                self.camera.zoom(pinch, at, &sheet);
            }
        }
        let projection = self.projection();
        let under = |at| projection.hex_at(at, size);
        if ui.input(|input| input.pointer.is_moving()) || response.hover_pos().is_none() {
            self.hover = response.hover_pos().and_then(under);
        }
        if ui.input(|input| input.pointer.primary_pressed()) {
            self.pressed_token = response.interact_pointer_pos().and_then(|pos| {
                self.moving_tokens
                    .iter()
                    .rev()
                    .find_map(|&(id, center, radius)| {
                        (center.distance_sq(pos) <= radius * radius).then_some(id)
                    })
            });
        }
        if response.clicked_by(PointerButton::Primary)
            && let Some(unit) = self.pressed_token.take()
        {
            actions.push(Action::Visit(Place::Unit(unit)));
            return;
        }
        let Some(hex) = response.interact_pointer_pos().and_then(under) else {
            return;
        };
        if response.clicked_by(PointerButton::Primary) {
            actions.push(Action::Press(hex));
        } else if response.clicked_by(PointerButton::Secondary) {
            actions.push(Action::MoveTo(hex));
        }
    }
}

impl App {
    pub(crate) fn show(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.now = ctx.time();
        self.receive();
        self.motion.tick(&ctx, self.now);
        self.stay_if_the_player_acts(&ctx);
        self.resume(&ctx);
        if self.pending.is_some() {
            ctx.request_repaint_after(REPLY_CHECK);
        }
        self.keyboard(&ctx);
        self.move_on(&ctx);
        self.follow_the_roads();
        self.weigh_the_site();
        let mut actions = Vec::new();
        screens::top_bar(self, ui, &mut actions);
        screens::side_panel(self, ui, &mut actions);
        if self.screen != Screen::Map {
            self.moving_tokens.clear();
            self.pressed_token = None;
        }
        CentralPanel::no_frame().show(ui, |ui| match self.screen {
            Screen::Map => self.map(ui, &mut actions),
            Screen::Log => screens::log::show(self, ui, &mut actions),
            Screen::Research => screens::research::tree(self, ui, &mut actions),
            Screen::Saves => screens::saves::show(self, ui, &mut actions),
            Screen::Settings => screens::settings::show(self, ui, &mut actions),
            Screen::Guide(page) => {
                screens::guide::show(&self.view.book, page, ui, &mut actions);
            }
        });
        self.notice_drawn = true;
        if !actions.is_empty() {
            ctx.request_repaint();
        }
        for action in actions {
            self.perform(action, &ctx);
        }
        self.had_focus = ctx.memory(|memory| memory.focused().is_some());
    }
}
