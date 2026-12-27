use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use desktop::{App, Command, Desk, Saves, Selection, Settings, Window};
use eframe::egui::Order as Layer;
use eframe::egui::accesskit::Role;
use eframe::egui::epaint::TextShape;
use eframe::egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Shape, Vec2};
use egui_kittest::kittest::{AccessKitNode, NodeT, Queryable, by};
use egui_kittest::{Harness, Node};
use rivals::{Memory, Turn};
use serde::Deserialize;
use session::Session;
use sim::{Hex, Order, UnitId, WorldDefinition};

use crate::window::{Gesture, POINTER_STEPS_PER_POINT};

pub const RULES: &str = include_str!("../../../../scenarios/rules/first-cities.json");
const OPENING: &str = include_str!("../../../../scenarios/rival.json");
const LONGEST_TAB_WALK: usize = 60;
const USUAL_STEP: f32 = 0.25;
const MINIMAP_FRAME: f32 = 3.0;
const MINIMAP_BUTTONS: [&str; 2] = ["Hide", "Minimap"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hands {
    Pointer,
    Keyboard,
}

type Mirror = Box<dyn FnMut(Gesture)>;

pub struct Table {
    pub harness: Harness<'static, Window>,
    pub desk: Desk,
    pub mirror: Option<Mirror>,
    pub folder: PathBuf,
    pub presses: usize,
    pointer: Pos2,
}

pub fn fresh_folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&folder);
    let _ = std::fs::remove_file(settings_beside(&folder));
    folder
}

pub fn settings_beside(folder: &Path) -> PathBuf {
    folder.with_extension("settings")
}

pub fn opening(rules: &str) -> Session {
    #[derive(Deserialize)]
    struct Scenario {
        world: WorldDefinition,
    }
    let scenario: Scenario = serde_json::from_str(OPENING).unwrap();
    Session::new(scenario.world, rules).unwrap()
}

impl Table {
    pub fn open(folder: PathBuf, size: Vec2) -> Self {
        Self::open_at_pace(folder, size, USUAL_STEP)
    }

    pub fn open_at_pace(folder: PathBuf, size: Vec2, seconds_per_frame: f32) -> Self {
        Self::open_with(RULES, folder, size, seconds_per_frame)
    }

    pub fn open_under(rules: &str, folder: PathBuf, size: Vec2) -> Self {
        Self::open_with(rules, folder, size, USUAL_STEP)
    }

    fn open_with(rules: &str, folder: PathBuf, size: Vec2, seconds_per_frame: f32) -> Self {
        let mut table = Self::at_setup(rules, folder, size, seconds_per_frame);
        table.start(opening(rules));
        table
    }

    pub fn setting_up(rules: &str, folder: PathBuf, size: Vec2) -> Self {
        Self::at_setup(rules, folder, size, USUAL_STEP)
    }

    fn at_setup(rules: &str, folder: PathBuf, size: Vec2, seconds_per_frame: f32) -> Self {
        let desk = Rc::new(RefCell::new(None));
        let seat = desk.clone();
        let saves = Saves::in_folder(&folder);
        let settings = Settings::in_file(&settings_beside(&folder));
        let harness = Harness::builder()
            .with_size(size)
            .with_max_steps(60)
            .with_step_dt(seconds_per_frame)
            .build_eframe(|creation| {
                let rules = rules.to_owned();
                let (window, desk) = Window::open(&creation.egui_ctx, rules, saves, settings);
                seat.replace(Some(desk));
                window
            });
        let desk = desk.take().unwrap();
        let mut table = Self {
            harness,
            desk,
            mirror: None,
            folder,
            presses: 0,
            pointer: Pos2::ZERO,
        };
        table.settle();
        table
    }

    pub fn start(&mut self, session: Session) {
        self.desk.start(session);
        self.settle();
    }

    pub fn is_playing(&self) -> bool {
        self.harness.state().game().is_some()
    }

    pub fn app(&self) -> &App {
        self.harness.state().game().expect("no game is open")
    }

    pub fn session(&self) -> &Session {
        self.desk.session().expect("no game is open")
    }

    pub fn disabled(&self, name: &str) -> bool {
        let named = |node: &AccessKitNode| {
            node.role() == Role::Button && node.label().as_deref() == Some(name)
        };
        let found = self.nodes(|node| named(node) && node.is_disabled());
        found.len() == 1
    }

    pub fn draw(&mut self) {
        self.harness.run_steps(2);
    }

    pub fn settle(&mut self) -> Vec<Command> {
        let mut answered = Vec::new();
        loop {
            self.draw();
            let commands = self.desk.answer_waiting();
            if commands.is_empty() {
                return answered;
            }
            answered.extend(commands);
        }
    }

    pub fn gesture(&mut self, gesture: Gesture) {
        self.presses += usize::from(matches!(
            gesture,
            Gesture::Button(_, true) | Gesture::Key(..)
        ));
        match gesture {
            Gesture::Point(at) => {
                let steps = POINTER_STEPS_PER_POINT as f32;
                let at = (at * steps).floor() / steps;
                self.pointer = at;
                self.harness.event(Event::PointerMoved(at));
            }
            Gesture::Button(button, pressed) => self.harness.event(Event::PointerButton {
                pos: self.pointer,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            }),
            Gesture::Key(modifiers, key) => self.harness.key_press_modifiers(modifiers, key),
        }
        if let Some(mirror) = &mut self.mirror {
            mirror(gesture);
        }
    }

    pub fn click_with(&mut self, button: PointerButton, at: Pos2) {
        self.gesture(Gesture::Point(at));
        self.gesture(Gesture::Button(button, true));
        self.gesture(Gesture::Button(button, false));
    }

    pub fn click(&mut self, at: Pos2) -> Vec<Command> {
        self.click_with(PointerButton::Primary, at);
        self.settle()
    }

    pub fn key(&mut self, key: Key) -> Vec<Command> {
        self.key_with(Modifiers::NONE, key)
    }

    pub fn key_with(&mut self, modifiers: Modifiers, key: Key) -> Vec<Command> {
        self.gesture(Gesture::Key(modifiers, key));
        self.settle()
    }

    fn nodes(&self, accept: impl Fn(&AccessKitNode) -> bool) -> Vec<(String, Rect)> {
        let label = |node: Node| {
            let text = node.accesskit_node();
            let name = text.label().or_else(|| text.value());
            (name.unwrap_or_default(), node.rect())
        };
        self.harness
            .query_all(by().predicate(accept))
            .map(label)
            .collect()
    }

    pub fn buttons(&self) -> Vec<(String, Rect)> {
        self.nodes(|node| node.role() == Role::Button)
    }

    pub fn texts(&self) -> Vec<(String, Rect)> {
        let written = |node: &AccessKitNode| {
            matches!(node.role(), Role::Label | Role::Button | Role::CheckBox)
                && !node.is_disabled()
        };
        let mut texts = self.nodes(written);
        texts.retain(|(text, _)| !text.is_empty());
        texts
    }

    pub fn described(&self, name: &str) -> String {
        let named = |node: &AccessKitNode| node.label().as_deref() == Some(name);
        let node = self.harness.get(by().predicate(named));
        node.accesskit_node().description().unwrap_or_default()
    }

    pub fn shapes(&self) -> Vec<(Shape, Rect)> {
        fn collect(shape: &Shape, clip: Rect, found: &mut Vec<(Shape, Rect)>) {
            match shape {
                Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect(shape, clip, found)),
                Shape::Noop => {}
                _ => found.push((shape.clone(), clip)),
            }
        }
        let mut found = Vec::new();
        for shape in &self.harness.output().shapes {
            collect(&shape.shape, shape.clip_rect, &mut found);
        }
        found
    }

    fn written(&self) -> Vec<(TextShape, Rect)> {
        let shapes = self.shapes().into_iter();
        let texts = shapes.filter_map(|(shape, clip)| match shape {
            Shape::Text(text) => {
                let rect = text.galley.rect.translate(text.pos.to_vec2());
                clip.contains(rect.center())
                    .then(|| (text, rect.intersect(clip)))
            }
            _ => None,
        });
        texts.collect()
    }

    pub fn painted(&self) -> Vec<(String, Rect)> {
        let texts = self.written().into_iter();
        let texts = texts.map(|(text, rect)| (text.galley.text().to_owned(), rect));
        texts
            .filter(|(text, rect)| {
                MINIMAP_BUTTONS.contains(&text.as_str()) || !self.is_under_the_minimap(*rect)
            })
            .collect()
    }

    pub fn smallest_text(&self) -> f32 {
        let texts = self.written().into_iter();
        let sizes = texts.flat_map(|(text, _)| {
            let parts = text.galley.job.sections.iter();
            let sizes: Vec<_> = parts.map(|part| part.format.font_id.size).collect();
            sizes
        });
        sizes.fold(f32::INFINITY, f32::min)
    }

    pub fn minimap(&self) -> Option<Rect> {
        let is_minimap = |node: &AccessKitNode| {
            node.role() == Role::Canvas && node.label().as_deref() == Some("Minimap")
        };
        self.nodes(is_minimap).first().map(|&(_, rect)| rect)
    }

    pub fn is_under_the_minimap(&self, rect: Rect) -> bool {
        let button = self.buttons().into_iter();
        let button = button.filter(|(name, _)| name.ends_with(" the minimap"));
        let picture = self.minimap().map(|rect| rect.expand(MINIMAP_FRAME));
        let mut covers = button.map(|(_, rect)| rect).chain(picture);
        covers.any(|cover| cover.intersects(rect))
    }

    pub fn map_texts(&self) -> Vec<(String, Rect)> {
        let buttons = self.buttons();
        let area = self.app().projection().area;
        let mut texts = self.written();
        texts.retain(|(text, rect)| {
            let covered = buttons.iter().any(|(_, over)| over.contains_rect(*rect))
                || self.is_under_the_minimap(*rect);
            area.contains_rect(*rect) && rect.width() > text.galley.rect.width() - 0.1 && !covered
        });
        let texts = texts.into_iter();
        texts
            .map(|(text, rect)| (text.galley.text().to_owned(), rect))
            .collect()
    }

    pub fn painted_in(&self, area: Rect) -> Vec<String> {
        let mut texts = self.painted();
        texts.retain(|(_, rect)| area.contains(rect.center()));
        texts.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
        texts.into_iter().map(|(text, _)| text).collect()
    }

    fn button_starting(&self, start: &str) -> (String, Rect) {
        let found: Vec<_> = self
            .buttons()
            .into_iter()
            .filter(|(name, _)| name.starts_with(start))
            .collect();
        assert_eq!(found.len(), 1, "buttons starting with {start}: {found:?}");
        found.into_iter().next().unwrap()
    }

    pub fn button(&self, name: &str) -> Rect {
        let mut buttons = self.buttons();
        buttons.retain(|(label, _)| label == name);
        assert_eq!(buttons.len(), 1, "buttons named {name}: {buttons:?}");
        buttons[0].1
    }

    pub fn has_button(&self, name: &str) -> bool {
        self.buttons().iter().any(|(label, _)| label == name)
    }

    pub fn reads(&self, text: &str) -> bool {
        self.harness.query_all_by_label_contains(text).count() > 0
    }

    pub fn push(&mut self, name: &str) -> Vec<Command> {
        let rect = self.button(name);
        let screen = self.harness.ctx.content_rect();
        assert!(
            screen.contains_rect(rect),
            "{name} is outside the window at {rect}"
        );
        self.click(rect.center())
    }

    pub fn focused(&self) -> String {
        let focused = self.nodes(|node| node.is_focused());
        focused.into_iter().map(|(label, _)| label).collect()
    }

    pub fn tab_to(&mut self, name: &str) {
        for _ in 0..LONGEST_TAB_WALK {
            let focused = self.nodes(|node| node.is_focused());
            if focused.iter().any(|(label, _)| label == name) {
                return;
            }
            self.key(Key::Tab);
        }
        panic!("Tab never reached {name}");
    }

    pub fn field(&self, name: &str) -> Rect {
        self.harness.get_by_label(name).rect()
    }

    pub fn type_text(&mut self, name: &str, text: &str) {
        self.harness.get_by_label(name).type_text(text);
        self.draw();
    }

    pub fn tab_to_field(&mut self, name: &str) {
        for _ in 0..LONGEST_TAB_WALK {
            if self.harness.get_by_label(name).is_focused() {
                return;
            }
            self.key(Key::Tab);
        }
        panic!("Tab never reached the field {name}");
    }

    pub fn point(&mut self, hands: Hands, hex: Hex) {
        match hands {
            Hands::Pointer => {
                self.bring_into_view(hex);
                let at = self.app().projection().center_of(hex);
                self.click(at);
            }
            Hands::Keyboard => self.walk(hex),
        }
    }

    pub fn bring_into_view(&mut self, hex: Hex) {
        for _ in 0..8 {
            let place = self.app().projection();
            let open = place.area.shrink(place.radius / 2.0);
            let at = place.center_of(hex);
            let on_top = self.harness.ctx.layer_id_at(at);
            if open.contains(at) && on_top.is_some_and(|layer| layer.order == Layer::Background) {
                return;
            }
            let reach = open.size() * 0.45;
            let shift = (open.center() - at).clamp(-reach, reach);
            let from = open.center() - shift / 2.0;
            self.gesture(Gesture::Point(from));
            self.gesture(Gesture::Button(PointerButton::Primary, true));
            self.gesture(Gesture::Point(from + shift / 2.0));
            self.gesture(Gesture::Point(from + shift));
            self.gesture(Gesture::Button(PointerButton::Primary, false));
            self.settle();
        }
        panic!("dragging never showed {hex}");
    }

    fn walk(&mut self, hex: Hex) {
        while self.app().cursor() != hex {
            let at = self.app().cursor();
            let key = if at.column < hex.column {
                Key::ArrowRight
            } else if at.column > hex.column {
                Key::ArrowLeft
            } else if at.row < hex.row {
                Key::ArrowDown
            } else {
                Key::ArrowUp
            };
            self.key(key);
            assert_ne!(self.app().cursor(), at, "the cursor is stuck at {at}");
        }
    }

    pub fn select(&mut self, hands: Hands, at: Hex, wanted: Selection) {
        for _ in 0..5 {
            if self.app().selection() == wanted {
                return;
            }
            self.point(hands, at);
            if hands == Hands::Keyboard {
                self.key(Key::Space);
            }
        }
        panic!("{at} never selected {wanted:?}");
    }

    fn select_unit(&mut self, hands: Hands, id: UnitId) {
        let at = self.app().view().unit(id).unwrap().at;
        self.select(hands, at, Selection::Unit(id));
    }

    pub fn give(&mut self, hands: Hands, order: &Order) -> Vec<Command> {
        match order {
            Order::Move { unit, path } => {
                self.select_unit(hands, *unit);
                let to = *path.last().unwrap();
                match hands {
                    Hands::Pointer => {
                        self.bring_into_view(to);
                        let at = self.app().projection().center_of(to);
                        self.click_with(PointerButton::Secondary, at);
                        self.settle()
                    }
                    Hands::Keyboard => {
                        self.walk(to);
                        self.key(Key::M)
                    }
                }
            }
            Order::FoundCity { settler } => {
                self.select_unit(hands, *settler);
                self.press_or(hands, "Found a city", Key::F)
            }
            Order::Improve {
                worker,
                improvement,
            } => {
                self.select_unit(hands, *worker);
                let start = format!("Build a {} in ", improvement.id());
                let (name, _) = self.button_starting(&start);
                let key = if improvement.id() == "road" {
                    Key::R
                } else {
                    Key::I
                };
                self.press_or(hands, &name, key)
            }
            Order::SetProduction { city, queue } => {
                let at = self.app().view().city(*city).unwrap().at;
                self.select(hands, at, Selection::City(*city));
                self.requeue(hands, *city, queue)
            }
            Order::BuyTile { city, tile }
            | Order::LockCitizen { city, tile }
            | Order::ReleaseCitizen { city, tile } => {
                let at = self.app().view().city(*city).unwrap().at;
                self.select(hands, at, Selection::City(*city));
                if self.app().cursor() != *tile {
                    self.point(hands, *tile);
                }
                match order {
                    Order::LockCitizen { .. } => self.press_or(hands, "Work this hex", Key::W),
                    Order::ReleaseCitizen { .. } => {
                        self.press_or(hands, "Release this citizen", Key::W)
                    }
                    _ => {
                        let price = self.app().view().city(*city).unwrap().purchase_cost;
                        let name = format!("Buy this hex for {} gold", price.hundredths() / 100);
                        self.press_or(hands, &name, Key::B)
                    }
                }
            }
            Order::Invest { city, .. } => {
                let at = self.app().view().city(*city).unwrap().at;
                self.select(hands, at, Selection::City(*city));
                let (name, _) = self.button_starting("Invest ");
                self.press_or(hands, &name, Key::G)
            }
            Order::BuyUnit { city, product } => {
                let at = self.app().view().city(*city).unwrap().at;
                self.select(hands, at, Selection::City(*city));
                let (name, _) = self.button_starting(&format!("Buy a {product} for "));
                let key = match product.as_str() {
                    "worker" => Key::H,
                    "swordsman" => Key::J,
                    _ => Key::K,
                };
                self.press_or(hands, &name, key)
            }
            Order::SetResearch { queue } => {
                let name = title(queue.last().unwrap());
                match hands {
                    Hands::Pointer => {
                        let button = self.research_button();
                        self.click(button.center());
                        let answered = self.push(&name);
                        let button = self.research_button();
                        self.click(button.center());
                        answered
                    }
                    Hands::Keyboard => {
                        self.key(Key::T);
                        self.tab_to(&name);
                        let answered = self.key(Key::Enter);
                        self.key(Key::Escape);
                        self.key(Key::Escape);
                        answered
                    }
                }
            }
            Order::GrantPassage(_) | Order::WithdrawPassage { .. } => {
                unreachable!("the window offers no orders for links")
            }
            Order::EndTurn => self.end_turn(hands),
        }
    }

    pub fn end_turn(&mut self, hands: Hands) -> Vec<Command> {
        match hands {
            Hands::Pointer if self.has_button("End turn") => self.push("End turn"),
            Hands::Pointer => self.push("End turn anyway"),
            Hands::Keyboard => self.key_with(Modifiers::SHIFT, Key::Enter),
        }
    }

    fn press_or(&mut self, hands: Hands, name: &str, key: Key) -> Vec<Command> {
        match hands {
            Hands::Pointer => self.push(name),
            Hands::Keyboard => {
                assert!(self.has_button(name), "no {name} button");
                self.key(key)
            }
        }
    }

    fn requeue(&mut self, hands: Hands, city: sim::CityId, queue: &[String]) -> Vec<Command> {
        let mut answered = Vec::new();
        while let Some(id) = self.app().view().city(city).unwrap().queue.first() {
            let name = format!("Remove {}", title(id));
            match hands {
                Hands::Pointer => answered.extend(self.push(&name)),
                Hands::Keyboard => {
                    self.tab_to(&name);
                    answered.extend(self.key(Key::Enter));
                    if !self.nodes(|node| node.is_focused()).is_empty() {
                        self.key(Key::Escape);
                    }
                }
            }
        }
        for id in queue {
            let name = format!("Add {}", title(id));
            match hands {
                Hands::Pointer => answered.extend(self.push(&name)),
                Hands::Keyboard => {
                    let digits = [
                        Key::Num1,
                        Key::Num2,
                        Key::Num3,
                        Key::Num4,
                        Key::Num5,
                        Key::Num6,
                        Key::Num7,
                        Key::Num8,
                        Key::Num9,
                    ];
                    let place = self.options().iter().position(|other| *other == name);
                    answered.extend(self.key(digits[place.unwrap()]));
                }
            }
        }
        answered
    }

    pub fn options(&self) -> Vec<String> {
        let mut options = self.buttons();
        options.retain(|(name, _)| name.starts_with("Add "));
        options.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
        options.into_iter().map(|(name, _)| name).collect()
    }

    pub fn research_button(&self) -> Rect {
        let research = &self.app().view().observation.research;
        match research.queue.front() {
            Some(id) => self.button_starting(&format!("{}: ", title(id))).1,
            None => self.button("No research chosen"),
        }
    }
}

pub fn overlapping(texts: &[(String, Rect)]) -> Option<(&str, &str)> {
    texts.iter().enumerate().find_map(|(index, (text, rect))| {
        let mut others = texts[index + 1..].iter();
        let touched = others.find(|(_, other)| rect.shrink(0.5).intersects(other.shrink(0.5)));
        touched.map(|(other, _)| (text.as_str(), other.as_str()))
    })
}

pub fn title(id: &str) -> String {
    let text = id.replace('_', " ");
    text[..1].to_uppercase() + &text[1..]
}

pub fn plan_turn(
    table: &mut Table,
    memory: &mut Memory,
    mut carry_out: impl FnMut(&mut Table, &Order),
) {
    let book = table.app().view().book.clone();
    let mut turn = Turn::new(memory);
    loop {
        let decision = turn.next(&table.app().view().observation, &book);
        carry_out(table, &decision.order);
        if decision.order == Order::EndTurn {
            return;
        }
    }
}
