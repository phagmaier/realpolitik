# Realpolitik

Original offline historical empire game for Linux, modeled on Civilization V with Vox Populi. One person plays against seven computer rivals. Match the mod's systems, depth and pacing with original content. The signature twist is the network: a city cut off from its capital loses what the empire shares.

## Picking up work

- For implementation read [Pickup](docs/TASKS.md#pickup) first. Take the next unblocked task and read its linked rules, not the whole backlog.
- The [campaign contract](docs/SPEC.md#campaign-contract) separates owner decisions from delegated design. Only changes to owner decisions need approval.
- Before designing a system, read its row in [parity](docs/PARITY.md) and the Vox Populi source it links. Write our rule in the spec, then implement from the spec. Never copy the mod's or the base game's code, number tables, text, names or art; the [license boundary](docs/research/strategy-games.md#license-boundary) says why.
- Use the [glossary](docs/GLOSSARY.md) for terms and the decision records for [architecture](docs/adr/0001-headless-rust.md) and [content effects](docs/adr/0002-content-effects.md).
- Keep rule changes, observable examples and affected tasks together. Record why a delegated rule changed and what evidence supports it. Do not create scaffolding for later tasks.

## Commands

Run from the workspace root. `mise install` provides the pinned Rust toolchain; the lab needs no display.

- `cargo run -p lab -- run scenarios/first-city.json` prints each step and its outcome as JSON. A malformed scenario prints nothing, names the field on standard error and exits with 1. A refused order is an outcome, not a failure.
- `cargo run -p lab -- explain scenarios/first-city.json --city 1` prints the acting empire's city ledger after the last step.
- Lab commands read `content/rules.json`. Add `--rules <file>` to any of them, or to the desktop, to use other rules. A save loads only with the rules it was made with. Tests use the frozen `scenarios/rules/first-cities.json`, so tuning `content/rules.json` should not break them; do not edit the copy to follow it.
- `cargo run -p lab -- run scenarios/expand.json --save target/opening.json --at-round 30` stops as round 30 opens. Omit `--at-round 30` to save after the last step, or replace the save options with `--autosave target/opening.json` to save each human turn.
- `cargo run -p lab -- resume target/opening.json scenarios/expand.json` checks the script through the saved order and prints the remaining steps. Without a script it prints the current observation.
- `cargo run -p lab -- replay target/opening.json` runs the recorded orders from setup and prints the final observation. Append a scenario to compare its orders with the complete recording. A difference names the first divergent order, round, actor, action and field. A saved position that its orders do not lead to is also an error.
- `cargo run -p lab -- trace scenarios/rival.json --round 1` prints a computer rival's decisions: goal, best alternatives with their factors, number considered and order. `continued` marks a plan kept from an earlier decision; it comes first even if another option now scores higher. Omit `--round 1` for every round. Traces are for development and never reach another player.
- `cargo test -p lab --test first_city` checks founding, growth, citizens, production and the ledger command. A scenario step `{"preview_lock": {"city": 1, "tile": {"column": 3, "row": 2}}}` shows the city as it would be after `lock_citizen`; `preview_release` does the same for `release_citizen`.
- `cargo test -p lab --test explore` checks movement, sight, memory and hidden-unit privacy. `scenarios/explore.json` shows the `observe`, `reachable` and `preview_move` steps and a surprise stop.
- `cargo test -p lab --test expand` checks the [60-round opening](scenarios/expand.json), borders, processes, civilian orders, research and unlock validation.
- `cargo test -p lab --test resume` checks exact continuation, replay, actor isolation and save failures. `cargo test -p session --lib` checks that a save in place counts and that a refused rival turn still ends. When a test edits a save through `serde_json::Value`, leave fractional amounts alone: 12.50 becomes 12.5, which the loader refuses.
- `cargo test -p lab --test names` checks city and empire names: no repeats even when a list runs out, saves, seeds, what a foreign name gives away, and refusal of bad lists. A scenario seat may name its `"civilization"`; otherwise it takes the next free one in `content/rules.json`.
- `cargo test -p lab --test standing` checks long walks, exploring, sleep, what stops them, and saves and scripts with standing orders. A scenario step `{"standing": {"unit": 2, "order": {"go_to": {"column": 8, "row": 0}}}}` gives one, `"order": "explore"`, `"order": "sleep"` and `"order": null` are the others, and `"standing_orders"` lists them. A result's `halted` names a unit that stopped and why. The steps a unit takes by itself appear as `moved` events of the order that opened the turn.
- `cargo test -p lab --test rival_opening` plays 20 seeds for 100 rounds and checks rival planning, hidden information, saved memory and the trace. A failing seed names a save to `replay`.
- `cargo test -p lab --test scale` builds a synthetic round 250 on an 80 × 52 map. It checks the world's size, that every seat ends its own turn, and exact continuation. The builder in `crates/lab/tests/scale/world.rs` writes an ordinary save, so other tests can load it.
- `cargo test --release -p lab --test scale -- --ignored --nocapture` times 20 of its late waits by system. Takes about a minute. Run it alone and on AC power, as in the [last measurement](docs/evidence/rp-018.md).
- `cargo test -p sim --test journeys` compares every route with the ordered search on 200 generated maps. For a change that must preserve decisions, `cargo test --release -p lab --test rival_opening --test scale -- --nocapture` prints the 20 opening fingerprints and one scale fingerprint. Compare by seed, not print order.
- `cargo test -p lab --test improvements` checks an improvement that exists only in JSON: work, saves, the rival planner, effects that count it, and the field named when content is wrong. It also plays the opening under the shipped rules.
- `cargo test -p sim --test effects` checks the effects examples, grant history, content validation and settlement 7. `cargo test -p sim --lib` checks the growth cost table.
- `nix develop -c cargo run --release -p desktop` opens the game on the rival opening. Games are kept in `~/.local/share/realpolitik/saves`, or under `$XDG_DATA_HOME`; set that variable to a scratch folder when testing. `lab resume` and `lab replay` read the same files.
- Settings are in `settings.json` beside the `saves` folder, so the same variable isolates them.
- `cargo test -p desktop --test notices` checks movement while giving orders, map marks, motion settings and the saved event log (L), including a first meeting during a rival's turn. `nix develop .#window-check -c cargo test --release -p desktop --test notices -- --ignored --nocapture` measures the log, settings and guide in real windows at both reference sizes.
- `cargo test -p desktop --test flow -- --nocapture` checks moving on to the next decision and the settings, and prints the presses a scripted 60 rounds needs without moving on, with it, and with units that also explore by themselves. Bring that figure to every owner build.
- `cargo test -p desktop --test first_cities` plays 60 rounds by pointer and by keyboard without a display and compares each order with the headless game. It also checks blocked input, saves, refusals and layout at both reference sizes.
- `cargo test -p desktop --test cities` plays the same 60 rounds and checks the time and figures beside every production choice against ledgers worked out from an edited save, the city banners at every zoom, and that the longest city names fit. `nix develop .#window-check -c cargo test --release -p desktop --test cities -- --ignored --nocapture` measures both in real windows at 1128 × 752 with scale 2 and at 1920 × 1080. Takes a few seconds.
- `cargo test -p desktop --test map` centers on every hex of the opening, and on a sample of an 80 × 52 and a crowded world, at five zooms with yields, an open city and a route. No text may touch another or fall below 13 points, and the view may not pass the edge. It also checks the default symbol, words and buttons of an improvement added in JSON. `nix develop .#window-check -c cargo test --release -p desktop --test map -- --ignored --nocapture real_window` measures land, borders and placed citizens in grayscale in a real window. Takes a few seconds. After changing map labels also run `cargo test --release -p desktop --test map -- --ignored --nocapture every_hex`, which visits every hex of the large world. Takes about two minutes on all cores.
- `nix develop .#window-check -c cargo test --release -p desktop --test first_cities -- --ignored --nocapture` repeats the 60 rounds, hex picking and text measurements in real windows. The rounds run as two halves side by side. They open in a private headless compositor, not on your desktop. Captures land in `target/tmp/captures`, and a divergence saves its picture. Takes about a minute and needs a graphics device.
- `nix develop .#window-check -c cargo test --release -p desktop --test full_size -- --ignored --nocapture` pans the same world while moving units, checks their arrivals and prints frame times and peak memory. It uses the same private compositor; run it alone.
- `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all --check`.

## Commit and push

- Commit and push to `main` without asking, whenever a change is finished and its checks pass. The owner approved this on 2026-12-25. Use a branch when work is risky or will stay unfinished, and delete it once merged.
- The [repository](https://github.com/phagmaier/realpolitik) is public and a push cannot be taken back. Before pushing, check that the change holds no secrets, personal data or material outside the [license boundary](docs/research/strategy-games.md#license-boundary).
- Ask before force-pushing, rewriting pushed history, publishing a release or changing repository settings.

## Protect the campaign

- Put legality and outcomes in the simulation. The desktop and lab drive the same session. Rival code receives only its own observation and memory. Do not leak hidden facts through previews, refusals, path costs or timing.
- Express content as effects data. If logic for one building, policy or civilization starts appearing in code, extend the effects vocabulary or register a named rule, because rivals, ledgers and the handbook all read that data.
- Preserve a minimal failing seed, content identity and order sequence for simulation defects. Compare the first divergent decision, not just the final score. A player-visible failure needs a player-visible check.
- Run the narrowest relevant package or scenario check. For presentation, also exercise a real Linux window and measure the capture. Keep small regression cases separate from hardware sign-off.
- Use the workspace manifests as the authority for tools. Add verified launch and check commands here as their targets land; planned commands in the queue are not evidence of a working build.
