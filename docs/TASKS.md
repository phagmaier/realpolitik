# Realpolitik delivery queue

[Campaign contract](SPEC.md#campaign-contract) · [Parity checklist](PARITY.md) · [Architecture](adr/0001-headless-rust.md#decision) · [Effects](adr/0002-content-effects.md) · [Terms](GLOSSARY.md)

## Pickup

- **Next: RP-017.**
- **Last done: RP-016** on 2026-12-25. On a synthetic full-size round 250, 20 turn waits took 2.7 s at the median and 3.1 s at p95 against a target of 5 s, with only the economy and exploration in place. Panning stayed at 60 frames a second and the game peaked at 196 MiB. City-states and roads were stand-ins inside the test. Rival path searches cost the most and nothing is cached yet; see the [evidence](evidence/rp-016.md). `cargo test -p lab --test scale` (3), `desktop` (35, and the 3 in a real window), Clippy and formatting passed. No game code changed. Changes to `crates/sim`, `crates/rivals`, `crates/session`, the map drawing or the synthetic world invalidate the timings.
- **Still valid from RP-015:** the [real-window evidence](evidence/rp-015.md) for 60 rounds by pointer and keyboard, hex picking and readable text. Changes to `content/`, `crates/*/src`, the opening scenario, the fonts or the locked shell invalidate it.
- **Owner build 1 is ready.** Run `nix develop -c cargo run --release -p desktop`. Question: is the turn rhythm pleasant, and can you read the map at a glance? The window has not been seen on the laptop's own panel or under Hyprland yet. Record the answers here as tasks before M2 starts.
- **Known limit from RP-016:** zoomed all the way out with yields shown, the figures of neighboring hexes [run into each other](evidence/rp-016.md#limits). Settle it with the owner's answer on reading the map at a glance.
- **Known limit from RP-014:** a wider probe of seeds 200 to 299 passed the same checks except seed 206. There the other seat held 20 cities, and the rival stopped at two: its settler spent rounds 77 to 99 walking to better sites that proved taken, and never tried the one poor hill still open. Judge this with the rival's later strategy work, not by tuning to one seed.
- **Added for RP-014:** a [conversion process](rules/settlement.md#production), because cities run out of M1 buildings well before round 100.
- **Saves are now format 3** because observations remember foreign city centers; older saves are refused.
- **Retired unstarted:** RP-001 to RP-008 on 2026-12-25, when the owner redirected the game toward Vox Populi. Their route fixture is now the first outcome of M2. Do not reuse those IDs.
- **Review boundary:** M1 starts after `3e9a9ef2171097ed062260821563fcbbcfef582f`. RP-017 reviews from there to a fixed end revision, never a moving branch.
- **Checks:** commands below are targets that each task creates; [Commands](../AGENTS.md#commands) lists the ones that exist. Run them from the workspace root and keep the reproduced outcome or failing input.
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

- [ ] **RP-017 — Review M1 and expand M2.** Review the recorded range against [A2, A4 and A7](SPEC.md#acceptance).
  - Look for hidden information reaching rivals or refusals, double payment, unguarded changes, saved derived state and content logic outside the effects system. Also settle one known edge: `replace` in `crates/session/src/save.rs` reports a failed save when only the last folder sync fails, although the new file is already in place. Fix defects or record the blocker. Record the end revision, then write M2's tasks.

## M2 — Early empire (outline)

Goal: the first 100 rounds feel like the opening of Vox Populi. Spec: [setup](SPEC.md#how-a-campaign-runs), [happiness](SPEC.md#happiness), [policies](SPEC.md#policies-and-ideology), [resources](SPEC.md#resources-and-trade).

- Faster rival turns before more content, in the [measured order](evidence/rp-016.md#what-to-cache): cheaper path searches, unused work, then fingerprints. Decisions and saves stay identical, and the scale measurement shows the gain.
- Connections: the [`closed-pass` fixture](rules/passage.md#fixture-closed-pass), step by step in the lab and then on the map, with roads derived into links, isolation and the shared resource pool. Derive links only when a road, city, junction or border changes.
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
- Repeat the [scale measurement](evidence/rp-016.md) with real wars. The turn wait must still be inside its target before M4 adds more systems.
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
