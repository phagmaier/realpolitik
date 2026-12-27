use std::collections::BTreeSet;

use desktop::Selection;
use eframe::egui::{Key, Modifiers};
use rivals::{Memory, Turn};
use sim::{CityId, Order, UnitId, UnitKind, Unresolved};

use crate::table::{Hands, Table, title};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Subject {
    Research,
    City(CityId),
    Unit(UnitId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scouting {
    ByHand,
    Left,
}

#[derive(Debug, Default)]
pub struct Presses {
    pub orders: usize,
    pub asking_what_is_next: usize,
    pub choosing_on_the_map: usize,
    pub ordering: usize,
    pub sleeping: usize,
    pub ending_turns: usize,
}

impl Presses {
    pub fn total(&self) -> usize {
        self.asking_what_is_next
            + self.choosing_on_the_map
            + self.ordering
            + self.sleeping
            + self.ending_turns
    }
}

fn subject(order: &Order) -> Subject {
    match *order {
        Order::Move { unit, .. }
        | Order::FoundCity { settler: unit }
        | Order::Improve { worker: unit, .. } => Subject::Unit(unit),
        Order::SetProduction { city, .. }
        | Order::LockCitizen { city, .. }
        | Order::ReleaseCitizen { city, .. }
        | Order::BuyTile { city, .. }
        | Order::BuyUnit { city, .. }
        | Order::Invest { city, .. } => Subject::City(city),
        Order::SetResearch { .. } => Subject::Research,
        Order::GrantPassage(_) | Order::WithdrawPassage { .. } => {
            unreachable!("only a script gives orders for links")
        }
        Order::EndTurn => unreachable!("ending the turn is nobody's order"),
    }
}

fn shown(table: &Table) -> Option<Subject> {
    if table.reads("Choose a goal.") {
        return Some(Subject::Research);
    }
    match table.app().selection() {
        Selection::Nothing => None,
        Selection::Unit(unit) => Some(Subject::Unit(unit)),
        Selection::City(city) => Some(Subject::City(city)),
    }
}

fn waiting(table: &Table) -> Vec<Subject> {
    let unresolved = table.app().view().unresolved.iter();
    let subjects = unresolved.map(|decision| match *decision {
        Unresolved::IdleUnit { unit } | Unresolved::IdleSettler { settler: unit } => {
            Subject::Unit(unit)
        }
        Unresolved::EmptyQueue { city } => Subject::City(city),
        Unresolved::IdleResearch => Subject::Research,
    });
    subjects.collect()
}

fn orders_for_this_turn(table: &Table, memory: &mut Memory) -> Vec<Order> {
    let mut world = table.session().world().clone();
    let book = world.rulebook().clone();
    let mut turn = Turn::new(memory);
    let mut orders = Vec::new();
    loop {
        let order = turn.next(&world.observe(), &book).order;
        if order == Order::EndTurn {
            return orders;
        }
        world.apply(&order).unwrap();
        orders.push(order);
    }
}

fn is_legal(table: &Table, order: &Order) -> bool {
    let mut world = table.session().world().clone();
    world.apply(order).is_ok()
}

fn may_come_first(table: &Table, plan: &[Order], index: usize) -> bool {
    let mut world = table.session().world().clone();
    let others = plan.iter().take(index).chain(&plan[index + 1..]);
    let mut reordered = std::iter::once(&plan[index]).chain(others);
    reordered.all(|order| world.apply(order).is_ok())
}

fn sends_an_explorer(table: &Table, order: &Order) -> bool {
    let Order::Move { unit, .. } = order else {
        return false;
    };
    let unit = table.app().view().unit(*unit).unwrap();
    UnitKind::EXPLORERS.contains(&unit.kind)
}

fn give(table: &mut Table, order: &Order, scouting: Scouting, presses: &mut Presses) {
    let hands = Hands::Pointer;
    let start = table.presses;
    let view = table.app().view();
    let chosen = match subject(order) {
        Subject::Research => None,
        Subject::City(id) => Some((view.city(id).unwrap().at, Selection::City(id))),
        Subject::Unit(id) => Some((view.unit(id).unwrap().at, Selection::Unit(id))),
    };
    if let Some((at, selection)) = chosen {
        if shown(table) == Some(Subject::Research) {
            table.key(Key::Escape);
        }
        table.select(hands, at, selection);
    }
    presses.choosing_on_the_map += table.presses - start;
    let start = table.presses;
    let answered = match order {
        Order::SetResearch { queue } if shown(table) == Some(Subject::Research) => {
            table.push(&title(queue.last().unwrap()))
        }
        _ if scouting == Scouting::Left && sends_an_explorer(table, order) => table.key(Key::E),
        _ => table.give(hands, order),
    };
    assert!(
        !answered.is_empty(),
        "{order:?}: {:?}",
        table.app().notice()
    );
    presses.ordering += table.presses - start;
    presses.orders += 1;
}

pub fn play_a_turn(
    table: &mut Table,
    memory: &mut Memory,
    scouting: Scouting,
    presses: &mut Presses,
) {
    let mut plan = orders_for_this_turn(table, memory);
    let mut commanded = BTreeSet::new();
    let mut passed = BTreeSet::new();
    while !plan.is_empty() {
        let shown = shown(table);
        let concerns = |order: &Order| Some(subject(order)) == shown;
        let next = (0..plan.len())
            .find(|&index| concerns(&plan[index]) && may_come_first(table, &plan, index));
        if let Some(index) = next {
            let order = plan.remove(index);
            if scouting == Scouting::Left && sends_an_explorer(table, &order) {
                plan.retain(|other| subject(other) != subject(&order));
            }
            give(table, &order, scouting, presses);
            commanded.extend(shown);
            continue;
        }
        let waiting = waiting(table);
        let idle = shown.filter(|subject| {
            matches!(subject, Subject::Unit(_))
                && waiting.contains(subject)
                && !commanded.contains(subject)
                && !plan.iter().any(concerns)
        });
        if idle.is_some() {
            table.key(Key::Z);
            presses.sleeping += 1;
        } else if waiting.is_empty() || !passed.insert(shown) {
            let order = plan.remove(0);
            if is_legal(table, &order) {
                give(table, &order, scouting, presses);
                commanded.insert(subject(&order));
            }
        } else {
            table.key(Key::Enter);
            presses.asking_what_is_next += 1;
        }
    }
    let modifiers = if waiting(table).is_empty() {
        Modifiers::NONE
    } else {
        Modifiers::SHIFT
    };
    let round = table.app().view().observation.round;
    table.key_with(modifiers, Key::Enter);
    assert_eq!(table.app().view().observation.round, round + 1);
    presses.ending_turns += 1;
}
