use std::collections::BTreeSet;
use std::sync::Mutex;

pub(crate) fn interned(id: &str) -> &'static str {
    static NAMED: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut named = NAMED.lock().unwrap();
    if let Some(known) = named.get(id) {
        return known;
    }
    let id: &'static str = Box::leak(id.into());
    named.insert(id);
    id
}
