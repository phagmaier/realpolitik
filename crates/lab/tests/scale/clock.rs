use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use rivals::Decision;

#[derive(Default)]
struct Tally {
    calls: usize,
    total: Duration,
}

#[derive(Default)]
pub struct Clock {
    pub seat: &'static str,
    calls: BTreeMap<String, Vec<Duration>>,
    wait: BTreeMap<String, Tally>,
    waits: Vec<BTreeMap<String, Tally>>,
}

fn ranked(sorted: &[Duration], percent: usize) -> f64 {
    let rank = (sorted.len() * percent).div_ceil(100).max(1);
    sorted[rank - 1].as_secs_f64() * 1000.0
}

fn spread(mut times: Vec<Duration>) -> String {
    times.sort();
    let [median, high, slowest] = [50, 95, 100].map(|percent| ranked(&times, percent));
    format!("{median:9.3} {high:9.3} {slowest:9.3}")
}

impl Clock {
    fn add(&mut self, name: String, took: Duration) {
        let tally = self
            .wait
            .entry(format!("{}: {name}", self.seat))
            .or_default();
        tally.calls += 1;
        tally.total += took;
        self.calls.entry(name).or_default().push(took);
    }

    pub fn time<T>(&mut self, name: &str, work: impl FnOnce() -> T) -> T {
        let started = Instant::now();
        let result = work();
        self.add(name.into(), started.elapsed());
        result
    }

    pub fn decide(&mut self, plan: impl FnOnce() -> Decision) -> Decision {
        let started = Instant::now();
        let decision = plan();
        self.add(
            format!("decide, ending in {:?}", decision.goal),
            started.elapsed(),
        );
        decision
    }

    pub fn next_wait(&mut self) {
        self.waits.push(std::mem::take(&mut self.wait));
    }

    pub fn report_calls(&self) {
        println!(
            "{:>7} {:>9} {:>9} {:>9}  ms per call",
            "calls", "median", "p95", "slowest"
        );
        for (name, times) in &self.calls {
            println!("{:7} {}  {name}", times.len(), spread(times.clone()));
        }
    }

    pub fn report_waits(&self) {
        println!(
            "{:>7} {:>9} {:>9} {:>9}  ms per wait",
            "calls", "median", "p95", "slowest"
        );
        let names: BTreeSet<_> = self.waits.iter().flat_map(BTreeMap::keys).collect();
        for name in names {
            let tallies: Vec<_> = self
                .waits
                .iter()
                .filter_map(|wait| wait.get(name))
                .collect();
            let calls: usize = tallies.iter().map(|tally| tally.calls).sum();
            let totals = tallies.iter().map(|tally| tally.total).collect();
            println!("{:7} {}  {name}", calls / self.waits.len(), spread(totals));
        }
        let totals = self
            .waits
            .iter()
            .map(|wait| wait.values().map(|tally| tally.total).sum());
        println!("{:7} {}  everything above", "", spread(totals.collect()));
    }
}
