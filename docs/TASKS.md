# Realpolitik delivery queue

[Campaign contract](SPEC.md#campaign-contract) · [Parity checklist](PARITY.md) · [Architecture](adr/0001-headless-rust.md#decision) · [Effects](adr/0002-content-effects.md) · [Terms](GLOSSARY.md)

## Pickup

- **Next: RP-009.** No implementation exists yet.
- **Last done:** none. RP-001 to RP-008 were retired unstarted on 2026-12-25, when the owner redirected the game toward Vox Populi. Their route fixture is now the first outcome of M2. Do not reuse those IDs.
- **Review boundary:** before RP-009, record the exact starting revision here. RP-017 reviews from there to a fixed end revision, never a moving branch.
- **Checks:** commands below are targets that each task creates, not existing commands. Run them from the workspace root and keep the reproduced outcome or failing input.
- **After a task:** remove its entry, then record last done, evidence, what would invalidate it and the next runnable ID here, in the same commit. Put the ID in the commit subject. Git history keeps completed entries.
- **Expanding a milestone:** its first task turns the outline into runnable tasks, using what the previous milestone taught. Continue the ID sequence.

## Milestones

| Milestone | The owner can… |
| --- | --- |
| M1 · First cities | found cities, explore and research against one rival in a window |
| M2 · Early empire | play the first 100 rounds on a real generated world |
| M3 · War | fight a rival that fights back sensibly |
| M4 · Neighbors | trade, negotiate, spread a religion and court city-states |
| M5 · Culture and people | pursue wonders, great people and tourism |
| M6 · Industry to information | play every era and system to the end of the technology graph |
| M7 · Endings and balance | win or lose by every path at a chosen difficulty |
| M8 · Release | install and play the finished campaign |

Each system lands complete in its milestone. That means rivals use it, ledgers explain it, the handbook lists it, saves and replays cover it, the interface reaches it and its parity row is satisfied. Placeholder art is fine before M8 if the asset ledger marks it.

**Owner builds.** Every milestone ends with a build the owner plays, with the question they should answer. Record their findings here as tasks before starting the next milestone. Waiting for feedback does not block expanding the next one.

## M1 — First cities

Prove the whole path once, small: content data → rules → rival → save → window. A fresh session should finish each task.

- [ ] **RP-009 — Found a city and watch it grow.** No dependency. [Settlement](rules/settlement.md).
  - Create the Cargo workspace (`license = "MIT"`) and lockfile, mise pin, `crates/sim`, `crates/lab` and `scenarios/first-city.json`: a small fixed hex map, one empire, one settler. Orders: found, set production, lock a citizen, end turn.
  - Deliver `cargo run -p lab -- run scenarios/first-city.json`, printing ordered results as JSON, with no display needed. Add the verified commands to `AGENTS.md`.
  - Check `cargo test -p lab --test first_city`: every row of the `first-city` table through settlement 6, then its variants. Leave settlement 7 to RP-010, because the storehouse has no effect yet. Malformed scenarios fail before any result, naming the field.

- [ ] **RP-010 — Let content change the rules.** Depends on RP-009. [Effects](adr/0002-content-effects.md#worked-example).
  - Write the worked example's cases as failing tests first, then the effects evaluator, `content/` loading and the ledger. Include one technology, building, policy and timed golden age, enough for the example only.
  - Check `cargo test -p sim --test effects`: every worked-example case, plus settlement 7 of `first-city`. `cargo run -p lab -- explain <scenario> --city <id>` prints the ledger. This interface is the costliest to change later, so stop and revise the decision record if a case does not fit.

- [ ] **RP-011 — Explore without seeing everything.** Depends on RP-009. [War](SPEC.md#war), [observation](GLOSSARY.md#observation-and-order).
  - Add terrain, rivers, movement costs, sight, stacking limits, remembered terrain and the actor observation type.
  - Check `cargo test -p lab --test explore`: a scout pays terrain costs and stops legally at a surprise unit. Two worlds that differ only in unseen units give identical observations, previews and refusals.

- [ ] **RP-012 — Grow into three cities.** Depends on RP-010 and RP-011. [Cities](SPEC.md#cities), [technology](SPEC.md#technology).
  - Add settlers that use up a citizen, city spacing, border growth, workers with two improvements, a research queue and about eight ancient technologies in the final content format.
  - Check `cargo test -p lab --test expand`: a scripted 60-round opening reaches three cities. Overflow, switching and zero science behave as specified. Content validation rejects a cycle, a missing reference and a technology that unlocks nothing.

- [ ] **RP-013 — Resume exactly.** Depends on RP-012. [Saves](SPEC.md#saves).
  - Add `crates/session`: actor order, world step, order history and versioned saves. Move orchestration there from the lab. Add `resume` and `replay` to the lab.
  - Check `cargo test -p lab --test resume`: save at round 30, resume, and match every later event. A changed order reports the first difference. A damaged file, incompatible version or interrupted write preserves both the session and the previous save.

- [ ] **RP-014 — Play against one rival.** Depends on RP-013. [Rivals](SPEC.md#computer-rivals).
  - Add `crates/rivals` with a first economy layer: scout, settle, improve, build and research by valuing effects. It receives an observation, never the world.
  - Check `cargo test -p lab --test rival_opening`: across 20 seeds, 100 rounds finish with no refused orders, stalls or empty queues; the rival founds at least three cities where land allows. Hidden changes never change its orders. A trace explains one settling and one research choice.

- [ ] **RP-015 — Play it in a window.** Depends on RP-014. [Interface](SPEC.md#interface).
  - Add `crates/desktop` and the locked Nix development shell. Show the map, fog, city screen, technology tree, next-decision button, alerts, ledgers, save and load. Set the atlas style here with a few original symbols, because every later screen inherits it.
  - Check `cargo test -p desktop --test first_cities` for selection, keyboard and pointer parity, and blocked input during the rival's turn. Then play 60 rounds full screen on the [reference laptop](SPEC.md#hardware-and-performance), measure labels and hex picking at 1128 × 752 points, and keep the capture and driver details.
  - **Owner build 1.** Question: is the turn rhythm pleasant, and can you read the map at a glance?

- [ ] **RP-016 — Measure a full-size world early.** Depends on RP-015. [Performance](SPEC.md#hardware-and-performance).
  - Build a synthetic 80 × 52 late-game world: eight empires with 12 cities each, 16 city-states, 400 units, 200 effect sources per empire and dense roads.
  - Check `cargo test -p lab --test scale` compares any cached result with the naive evaluator. Record release-mode time for settlement, visibility, connections, rival decisions, frame time and memory on the [reference laptop](SPEC.md#hardware-and-performance). Name the dominant cost and decide what to cache. This is an early warning, not the release gate.

- [ ] **RP-017 — Review M1 and expand M2.** Depends on RP-016. Review the recorded range against [A2, A4 and A7](SPEC.md#acceptance).
  - Look for hidden information reaching rivals or refusals, double payment, unguarded changes, saved derived state and content logic outside the effects system. Fix defects or record the blocker. Record the end revision, then write M2's tasks.

## M2 — Early empire (outline)

Goal: the first 100 rounds feel like the opening of Vox Populi. Spec: [setup](SPEC.md#how-a-campaign-runs), [happiness](SPEC.md#happiness), [policies](SPEC.md#policies-and-ideology), [resources](SPEC.md#resources-and-trade).

- Connections: the [`closed-pass` fixture](rules/passage.md#fixture-closed-pass), step by step in the lab and then on the map, with roads derived into links, isolation and the shared resource pool.
- World generation at full size: continents, rivers, features, resources, natural wonders, ruins and validated starts for eight empires and 16 city-states. Test 200 seeds with bounded retries.
- Happiness with world medians, local causes, golden ages, celebrations and gold investment.
- The complete technology graph as a design document first: 80 entries, eight eras, prerequisites and what each unlocks. Then ancient and classical content.
- The three opening policy trees and pantheon beliefs.
- Four civilizations, with sources and at least one example each of when their ability is not the best move.
- Content: about 18 technologies, 15 buildings, 21 policies, 14 pantheons and all 40 resources.
- **Owner build 2.** Question: did you face a real choice about settling, policies and happiness by round 100?

## M3 — War (outline)

Goal: a rival that moves armies competently on one-unit-per-hex terrain. This is the riskiest rival work, so it comes before most content. Spec: [war](SPEC.md#war), [rivals](SPEC.md#computer-rivals).

- Combat with the [damage table](SPEC.md#damage), healing, zones of control, experience, promotions, upgrades, supply and war weariness.
- City strength, bombardment, blockade, capture, annexing, puppets, razing, liberation and capital loss.
- Barbarian camps, raids and captured civilians.
- Coastal and early ocean combat, embarkation and naval blockade.
- **Tactical rival:** a suite of at least 25 small battle positions with acceptable and unacceptable outcomes, such as focusing fire, protecting ranged units, not feeding units into a pass one by one, taking a weakly held city and leaving a hopeless siege. The suite grows with every defect found.
- **Operational rival:** muster, escort, reinforce and withdraw. Rival-against-rival wars across 50 seeds end in captures and peace, not permanent stalemate.
- Content: the medieval technologies; ancient to medieval units, about 25 types and 30 promotions.
- **Owner build 3.** Question: did a rival's army ever surprise you, or ever look foolish?

## M4 — Neighbors (outline)

Goal: peaceful play is as rich as war. Spec: [foreign affairs](SPEC.md#foreign-affairs), [religion](SPEC.md#religion), [trade](SPEC.md#resources-and-trade).

- Opinions with named reasons, the full deal table, friendships, denunciations, defensive pacts, research agreements, joint wars and peace terms.
- Passage rights per link as a tradeable item. A rival prices a pass by what closing it would cost the user, and by what its own dependence is worth.
- City-states: five types, temperaments, influence, 14 request kinds, protection, tribute, alliance and liberation.
- Trade routes, internal and foreign, with plunder. An internal route can reconnect an isolated city.
- Religions from founding to reformation, with pressure, missionaries and inquisitors.
- Content: renaissance technologies and units; medieval and renaissance buildings; the three middle policy trees; the remaining 36 beliefs; the other four civilizations.
- **Owner build 4.** Question: could you predict which rival would betray you, and why?

## M5 — Culture and people (outline)

Goal: a player who never fights has a full game. Spec: [great people](SPEC.md#golden-ages-and-great-people), [culture and tourism](SPEC.md#culture-and-tourism), [cities](SPEC.md#cities).

- Specialists, ten kinds of great people and their improvements.
- World wonders with races and consolation, and national wonders.
- Great works, themed sets, trading works, archaeology from recorded events, tourism and influence.
- Rivals choose which wonders to race for and which to give up.
- Content: 36 world wonders, 12 national wonders and great works from sourced history.
- **Owner build 5.** Question: were you ever torn between a wonder and something you needed?

## M6 — Industry to information (outline)

Goal: every era and every remaining system. Spec: [ideology](SPEC.md#policies-and-ideology), [espionage](SPEC.md#espionage), [congress](SPEC.md#world-congress), [vassals](SPEC.md#empires).

- Industrial to information technologies, buildings and units, including railways, air power, carriers, missiles and nuclear weapons with defenses.
- The three late policy trees, three ideologies with 48 tenets, and public opinion.
- Monopolies, eight corporations and franchises.
- Espionage: networks, ten missions, counterspies and diplomats.
- Vassalage and coalition wars.
- World congress with 18 measures, projects and vote trading.
- Tactical positions for air and nuclear war added to the M3 suite.
- Every [content target](SPEC.md#content-targets) reached. The lab reports counts by kind and the share of named rules.
- **Owner build 6.** Question: does the late game stay interesting, or become housekeeping? Record decisions per round by era.

## M7 — Endings and balance (outline)

Goal: every path is winnable, by people and rivals, near the intended pace. Spec: [endings](SPEC.md#endings), [pacing](SPEC.md#pacing).

- All five endings with live progress, a replayable winning order sequence each, and rivals that pursue and block them. Assert every row of the [vote example](SPEC.md#winning-the-diplomatic-vote).
- Eight difficulty levels with disclosed bonuses, set only after the equal-rules baseline.
- Balance campaigns: at least 200 rival-only games with rotated seats, starts and civilizations. Report wins by path, civilization, policy and seat, era arrival against the pacing targets, stalled empires and never-chosen content.
- **Owner build 7.** Question: play one full game to a result. Which path did you consider and reject, and why?

## M8 — Release (outline)

Goal: the full campaign, ready to install. Spec: [interface](SPEC.md#interface), [performance](SPEC.md#hardware-and-performance), [acceptance](SPEC.md#acceptance).

- Replace all placeholder art: terrain, units, buildings, wonders, leaders and icons in the atlas style, with provenance for each asset.
- Sound cues and background music, original or permissively licensed with provenance.
- Handbook polish, first-time hints, settings, key bindings and a full keyboard-only game.
- A Linux package that runs without development tools.
- Hardware sign-off on the [reference laptop](SPEC.md#hardware-and-performance), from real late-game saves rather than the RP-016 synthetic world.
- Final review from the previous boundary for leaks, save compatibility, unreachable paths and performance, with evidence for every [acceptance](SPEC.md#acceptance) row.
- **Owner build 8** is the release candidate.
