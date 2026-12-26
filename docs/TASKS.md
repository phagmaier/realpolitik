# Realpolitik delivery queue

[Campaign contract](SPEC.md#campaign-contract) · [Parity checklist](PARITY.md) · [Architecture](adr/0001-headless-rust.md#decision) · [Effects](adr/0002-content-effects.md) · [Terms](GLOSSARY.md)

## Pickup

- **Next: RP-018.**
- **Last done: RP-017** on 2026-12-25. The [review of M1](evidence/rp-017.md) fixed four defects: a good save reported as failed, which also used up every autosave slot; a crash leftover that blocked saving; a replay that passed a save disagreeing with its own orders; and first meetings the player was never told about. All lab, session, sim, rivals and desktop checks passed afterwards, as did Clippy and formatting.
- **Still valid:** the RP-015 [real-window evidence](evidence/rp-015.md) and the RP-016 [timings](evidence/rp-016.md), both [rerun after the fixes](evidence/rp-017.md#reruns). Changes to `content/`, `crates/*/src`, the opening scenario, the fonts or the locked shell invalidate the first. Changes to `crates/sim`, `crates/rivals`, `crates/session`, the map drawing or the synthetic world invalidate the second.
- **Owner build 1 is ready.** Run `nix develop -c cargo run --release -p desktop`. Question: is the turn rhythm pleasant, and can you read the map at a glance? The window has not been seen on the laptop's own panel or under Hyprland yet. Record the answers here as tasks. RP-018 to RP-022 change nothing the question asks about, so they can go ahead; settle the answers before RP-023, which redraws the map.
- **Known limit from RP-016:** zoomed all the way out with yields shown, the figures of neighboring hexes [run into each other](evidence/rp-016.md#limits). RP-023 settles it with the owner's answer on reading the map at a glance.
- **Known limit from RP-014:** a wider probe of seeds 200 to 299 passed the same checks except seed 206. There the other seat held 20 cities, and the rival stopped at two: its settler spent rounds 77 to 99 walking to better sites that proved taken, and never tried the one poor hill still open. Judge this with the rival's later strategy work, not by tuning to one seed.
- **Saves are format 3.** Older saves are refused. RP-019 moves to format 4.
- **Retired unstarted:** RP-001 to RP-008 on 2026-12-25, when the owner redirected the game toward Vox Populi. Their route fixture is now RP-020. Do not reuse those IDs.
- **Review boundary:** M1 is reviewed through `898a8b6a3c65b79e55914a251210dd4fbbca8aff`. M2's review starts after it, so it also covers the RP-017 fixes. Review to a fixed end revision, never a moving branch.
- **Checks:** commands below are targets that each task creates; [Commands](../AGENTS.md#commands) lists the ones that exist. Run them from the workspace root and keep the reproduced outcome or failing input.
- **After a task:** remove its entry, then record last done, evidence, what would invalidate it and the next runnable ID here, in the same commit. Put the ID in the commit subject. Git history keeps completed entries.
- **Expanding a milestone:** the last task of the previous one turns the outline into runnable tasks, using what it taught. Continue the ID sequence.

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

**Owner builds.** Every milestone ends with a build the owner plays, with the question they should answer. Record their findings here as tasks before starting work they could change. Waiting for feedback does not block anything else.

## M2 — Early empire

Goal: the first 100 rounds feel like the opening of Vox Populi. Before each system, read its [parity](PARITY.md) row and write the rule in the spec. A task that adds a system also covers its ledger, rival use, save and replay, and the screen that reaches it. Commands named below do not exist until their task adds them.

**Why this order.**

- Speed comes first. A wait already takes three fifths of its target. Identical decisions are easy to prove while no rule is changing, and every later check plays whole campaigns, so the gain pays back at once.
- The network comes next because it is the signature and the least proven rule. Then the world it runs on, then the systems that pay into both, then the civilizations that bend them.
- Fingerprints are third in the [measured order](evidence/rp-016.md#what-to-cache) but wait for RP-037. A new scheme changes what every save records, and the state it covers grows with each task here.

### Speed and groundwork

- [ ] **RP-018 — Plan rival turns faster.** No dependency. [Measured order](evidence/rp-016.md#what-to-cache), steps 1 and 2.
  - Search paths over flat arrays and step straight to the six neighbors. Work out what a free worker is worth only for a building that grants one. Keep the present search in the tests as an oracle.
  - Before changing anything, record the fingerprint of the final position for the 20 `rival_opening` seeds and for one round of the scale world. They must be the same afterwards.
  - Check `cargo test -p sim --test journeys`: on 200 random maps both searches agree on every hex's turns, cost, certainty and route. Then repeat the timed scale run. Aim for a p95 under 2.3 s, and record where the time went if it misses.

- [ ] **RP-019 — Let content add an improvement.** No dependency. [Effects](adr/0002-content-effects.md#decision).
  - Farm and mine are a Rust enum today, and only mines can be counted by an effect. Make improvements content entries and count any of them by ID.
  - A save stores improved hexes, and unfinished projects, as whole tiles with their final yields. Nothing else changes a tile yet, so this is harmless now, but a finishing farm would erase a road or a new feature. Store only the change. This makes saves format 4.
  - The M1 tests read the shipped rules, so tuning content would break them. Give the lab a `--rules <file>` option and those tests a frozen copy of today's rules.
  - Check `cargo test -p lab --test improvements`: an improvement added only in JSON is built by a worker, chosen by the rival planner, counted by an effect and restored from a save halfway through. The window draws it with a default symbol. A bad terrain or reference fails on load and names the field.

### The network

- [ ] **RP-020 — Close a pass.** Depends on RP-019. [Passage](rules/passage.md).
  - Read links and passage rights from a scenario. Find each city's route, pay its connection gold, and report isolation with its count of unhappy citizens. Only a link's controller can grant or withdraw passage. Rights change by scripted order for now; M4 makes them tradeable.
  - Check `cargo test -p lab --test passage` with `scenarios/closed-pass.json`: every column of the [fixture](rules/passage.md#fixture-closed-pass) except iron, repeated previews, a bypass finished before the closure, the tie between equal paths, blocked and repaired links, an expiring grant, a save after step 2 and each kind of malformed link.

- [ ] **RP-021 — Share iron only while connected.** Depends on RP-020. [Resources](SPEC.md#resources-and-trade), [isolation](rules/passage.md#what-isolation-changes).
  - Add bonus, luxury and strategic resources as content, one of each for now. An improvement connects a resource, connected cities pool theirs, and an isolated city keeps its own. Users of a strategic resource occupy the stock. Let cities train one unit that needs iron; it cannot fight until M3.
  - Check `passage`: the fixture's iron column; a paused unit that keeps its iron and finishes exactly once; B's own mine; and an empire pushed over its limit when a mine is withheld. The same iron is never promised twice.

- [ ] **RP-022 — Build roads that become links.** Depends on RP-021. [Links](rules/passage.md#links).
  - Workers lay roads hex by hex, beside any improvement, and roads speed movement. Derive links again only when a road, city, junction or border changes. Rivals value a road by what the joined city gains. Replace the stand-in roads in the scale world with real ones.
  - Check `cargo test -p lab --test roads`: a hex map of the closed pass, with its own table, goes through the same four steps. After each of 500 random changes the links match a full derivation. A foreign road built out of sight changes no preview and no rival decision. Across the 20 seeds, rivals connect every city that land allows.

- [ ] **RP-023 — Show what a closed pass costs.** Depends on RP-022 and the owner's answers to build 1. [Interface](SPEC.md#interface).
  - Draw roads and a connections overlay, and preview opening or closing a link. Selecting an isolated city says what stopped, what still works, who can reopen the route and what could bypass it, from the player's observation alone. Settle the crowded yield figures at the widest zoom.
  - Check `cargo test -p desktop --test network` by pointer and by keyboard: the hex map of the closed pass gives the lab's numbers at each step, and an unseen road is never mentioned. Measure the new labels in a real window.

### The world

- [ ] **RP-024 — Generate a world.** No dependency. [Setup](SPEC.md#how-a-campaign-runs).
  - From one seed, make 80 × 52 hexes of continents, coast, rivers, mountains, climates and features, with starts for eight empires and 16 city-states. Bound the attempts. `lab generate --seed <n>` prints a summary and a text map.
  - Check `cargo test -p lab --test generate`: 200 seeds each meet every start rule in the spec except the one on luxuries, and the same seed gives the same world. Report land share, continents and attempts. A layout that cannot be solved stops within its bound and names the seed and the rule it broke.

- [ ] **RP-025 — Fill the world with things to find.** Depends on RP-021 and RP-024. [Content targets](SPEC.md#content-targets).
  - Add all 40 resources with the improvements they need, 12 natural wonders, and ruins that reward the first visitor. Rivals explore for them and value sites by them.
  - Check `generate` again on 200 seeds: two different luxuries within reach of every start, and every resource placed somewhere. A ruin pays one seat once, across saves and replays. Nothing out of sight shows in a yield, preview or refusal.

- [ ] **RP-026 — Start a new game.** Depends on RP-025. [Setup](SPEC.md#how-a-campaign-runs), [city-states](SPEC.md#city-states).
  - Open on a setup screen with an optional seed, in place of the fixed opening. City-states are seats that hold one city and develop it; they do not deal until M4.
  - Check `cargo test -p lab --test campaign`: on five seeds, eight computer empires and 16 city-states play 100 rounds without a refused order, a stall or an empty queue, and a resumed game matches. In the window, start by pointer and by keyboard; a failed setup leaves the current game alone. Record the turn wait at round 100, the first on a real world.

### The economy

- [ ] **RP-027 — Make gold scarce.** Depends on RP-022. [Treasury](SPEC.md#resources-and-trade), [investment](SPEC.md#cities).
  - Units, buildings and roads cost upkeep, and an empty treasury follows the shortfall rule. Gold buys civilians, who arrive with no movement, and invests in a building once. Rivals keep a reserve before spending.
  - Check `cargo test -p lab --test treasury`: a shortfall suspends spending in the displayed order, then disbands one unit a round until solvent, never blocks the end of a turn and never leaves a debt. An investment cannot be made twice, even across a save or a changed queue.

- [ ] **RP-028 — Give citizens reasons to be unhappy.** Depends on RP-021 and RP-027. [Happiness](SPEC.md#happiness).
  - Compare each city with public world medians. Add isolation and starvation, and let luxuries and buildings answer them. Name a cause and a remedy for every unhappy citizen. Rebels and defecting cities wait for combat in M3.
  - Check `cargo test -p lab --test happiness`: every row of the spec's table; each need and local cause alone; and the closed pass, which moves the score only while it is closed. All seats see the same medians. A rival below 50 changes what it builds or where it settles.

- [ ] **RP-029 — Celebrate.** Depends on RP-028. [Golden ages](SPEC.md#golden-ages-and-great-people).
  - Surplus happiness fills the golden age meter, and each age makes the next cost more. A city asks for a luxury and celebrates when it arrives through the shared pool.
  - Check `cargo test -p lab --test celebration`: an age lasts ten rounds and pays in its last one, including when a second starts early. An isolated city does not celebrate what it cannot receive, and reopening the pass never pays twice.

- [ ] **RP-030 — Let cities run themselves.** Depends on RP-028. [Citizens and workers](SPEC.md#cities).
  - Add governor focuses, a way to release a locked citizen, and automated workers. The player can lock a tile today but cannot let it go.
  - Check `cargo test -p lab --test governor`: each focus changes the right yield without starving the city, a release returns the citizen to the governor, and automation uses only the player's own observation. Report how often a 60-round game asks the player to reopen a city that has not changed.

### Knowledge and government

- [ ] **RP-031 — Design the technology graph.** No dependency. [Technology](SPEC.md#technology), [pacing](SPEC.md#pacing).
  - Write `docs/rules/technology.md`: 80 entries in eight eras, with prerequisites, what each unlocks and a cost curve that fits the pacing table. Mark what M2 builds. Original names and structure, inside the [license boundary](research/strategy-games.md#license-boundary).
  - Check `cargo test -p sim --test technology_design`, which reads the table: 80 distinct IDs, no cycle or missing reference, every entry unlocks something, nothing is unlocked twice, and most entries after the first era need two or more others.

- [ ] **RP-032 — Reach the classical era.** Depends on RP-026, RP-030 and RP-031. [Pacing](SPEC.md#pacing).
  - Bring content to about 18 technologies and 15 buildings, with an event on entering an era. The research screen repeats the 10% and 4% cost rules as its own text; make it read the rule instead, because tuning will change them.
  - Check `campaign`: over 20 generated worlds the leading empire enters the classical era in a median round between 45 and 65. Report every entry no rival ever chose, and explain or fix each.

- [ ] **RP-033 — Adopt policies.** Depends on RP-032. [Policies](SPEC.md#policies-and-ideology).
  - Add the three opening trees: 21 entries with openers and completion bonuses. First write down how a city's culture both claims land and buys policies, because today each city spends its own on land only. Costs rise with policies and cities.
  - Check `cargo test -p lab --test policies`: order, prerequisites, rising cost and completion; adopting costs once across a save and replay. A compact start and a wide start lead rivals to different trees.

- [ ] **RP-034 — Found a pantheon.** Depends on RP-032. [Religion](SPEC.md#religion).
  - Add faith as a yield and 14 pantheon beliefs, each held by one empire. Earlier seats choose first in a tie.
  - Check `cargo test -p lab --test pantheon`: a taken belief is refused with its reason, two seats that qualify in one round resolve by seat, and rivals pick by what their land yields. A belief held by an empire nobody has met is not revealed by name.

### Identity and evidence

- [ ] **RP-035 — Play a civilization.** Depends on RP-033 and RP-034. [Content targets](SPEC.md#content-targets).
  - Add four civilizations, each with one ability and three unique units, buildings or improvements. Cite a source for each historical claim and give one example of when the ability is not the best move. Setup shows strengths and limits.
  - The first ability that effects cannot express becomes a [named rule](adr/0002-content-effects.md#decision). Make the lab report their share, which must stay under one in ten.
  - Check `cargo test -p lab --test civilizations`: each unique replaces or adds what it says, and no crate names a civilization outside a named rule. Rivals play all four in `campaign`, and each example runs as a scenario.

- [ ] **RP-036 — Look it up in the handbook.** Depends on RP-035. [Handbook](SPEC.md#interface).
  - A searchable reference with an entry for every unit, building, technology, policy, belief, resource, improvement and concept. Rules text comes from content. Every name in a ledger or refusal links to its entry.
  - Check `cargo test -p desktop --test handbook`: every content entry has one, a changed amount changes the text, and search works by pointer and by keyboard. Measure the text in a real window at both reference sizes.

- [ ] **RP-037 — Measure the early empire.** Depends on RP-036. [Performance](SPEC.md#hardware-and-performance).
  - Replace the remaining stand-ins in the scale world with the real systems and time 20 waits again, along with waits from round 100 of generated worlds. Then make fingerprints cost only what changed, and cache city ledgers if the measurement still points there. Compare any cache with the naive evaluator.
  - Check the timed scale run and `full_size` on the [reference laptop](SPEC.md#hardware-and-performance). A late p95 above 4 s leaves too little for war and trade, so cut it before M3.
  - **Owner build 2.** Question: did you face a real choice about settling, policies and happiness by round 100?

- [ ] **RP-038 — Review M2 and expand M3.** Depends on RP-037. Review from the [boundary](#pickup) to a fixed end revision against [A1, A2, A4 and A5](SPEC.md#acceptance).
  - Look for hidden roads, rights or beliefs reaching a rival, a preview or a median; connection gold, investments, ruins or celebrations paid twice; links that go stale after a change; and content logic outside the effects system. Then write M3's tasks.

## M3 — War (outline)

Goal: a rival that moves armies competently on one-unit-per-hex terrain. This is the riskiest rival work, so it comes before most content. Spec: [war](SPEC.md#war), [rivals](SPEC.md#computer-rivals).

- Combat with the [damage table](SPEC.md#damage), healing, zones of control, experience, promotions, upgrades, supply and war weariness.
- City strength, bombardment, blockade, capture, annexing, puppets, razing, liberation and capital loss.
- Barbarian camps, raids and captured civilians. Rebels and defecting cities at very low [happiness](SPEC.md#happiness), left over from M2.
- Foreign units carry their owner's running number, which hints at how many it has trained. Hide that once armies matter.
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
