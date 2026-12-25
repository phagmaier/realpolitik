# Realpolitik delivery queue

[Campaign contract](SPEC.md#campaign-contract) · [Package ownership](adr/0001-headless-rust.md#decision) · [Terms](GLOSSARY.md)

## Pickup

- **Next: RP-001.** No implementation tasks completed. Start from the planning commit. The first deliverable is evidence for a single decision; the first player release remains the entire campaign.
- **Review boundary:** before RP-001 record the exact starting revision here. Before RP-008 capture the last implementation revision. Review the interval between the two; never record a moving branch as reviewed.
- **Checks:** these are intended targets, not existing commands. Each task creates the specific target it names. Run it from the workspace root and retain the reproduced outcome or failure input, not a generic assertion that the build passed.
- **Progress:** after a task, retire its checklist entry, record last done, evidence, invalidation conditions and next runnable ID here in the same commit. Include the ID in the commit subject. Git history retains completed entries. Keep IDs stable when splitting later work. Only independent tasks with disjoint owners should run in parallel.

## First engineering checkpoint — the price of losing a pass

Prove the defining decision through the same rules a human and rival will use. This is not a reduced campaign or a separately shipped scenario. The [passage contract](rules/passage.md) supplies the missing fixture data. Do not create empty packages for future milestones.

- [ ] **RP-001 — Ask which route serves a city.** No dependency. [A1](SPEC.md#acceptance), [path rules](rules/passage.md#finding-a-route).
  - Create `crates/sim`, `crates/lab`, the root Cargo workspace and lockfile, mise pin, `scenarios/closed-pass.json` and `crates/lab/tests/passage.rs`. Include only the initial links, actors, cities, control and passage needed to answer this question. Establish a reproducible headless toolchain on Linux; add native build inputs only where needed.
  - Deliver `cargo run -p lab -- inspect scenarios/closed-pass.json --actor home --city B`. Emit machine-readable route IDs, cost and service; return nonzero with a field-specific diagnostic on malformed input. No GUI runtime or display required. Document the verified invocation in the agent entry point.
  - Check `cargo test -p lab --test passage`: open gives `p1,p2` and 2; without the grant B is isolated, not free to reach. The seat has service without links. Missing endpoints, duplicate IDs and nonpositive costs fail before a result is emitted. A permuted equal-cost graph chooses the same route.

- [ ] **RP-002 — Predict and execute a closure.** Depends on RP-001. [A1](SPEC.md#acceptance), [fixture variants](rules/passage.md#fixture-closed-pass).
  - `crates/sim` order, observation and route modules; `crates/lab` scenario runner; `scenarios/closed-pass.json`. Add the scripted sequence of legitimate controller, construction and expiry events. Expose `cargo run -p lab -- run scenarios/closed-pass.json` with ordered, actor-scoped results. Separate privileged fixture setup from legal play orders.
  - Check `cargo test -p lab --test closure`: preview twice without changing the world, refuse a non-controller, close, finish the bypass, reopen. Also finish first, close, block, repair and expire. Recalculate before the next order, not next round. A hidden unrelated road or unit must not appear in a preview. Compare changed route and cause, not just a final flag.

- [ ] **RP-003 — Account for the cost of isolation.** Depends on RP-002. [A1](SPEC.md#acceptance), [service effects](rules/passage.md#what-service-changes).
  - `crates/sim` settlement, practice and stores rules; enrich the fixture with the specified workshop, contract and force. Extend the existing runner's per-step report. Settle from one consistent state; queries cannot earn benefits.
  - Check `cargo test -p lab --test isolation`: assert every row of the worked example, including local output, lost access, stores and restored trade. Verify the prebuilt bypass, expired contract, project interruption, substitute work and exact-once resumption. The cut never eliminates B or its force.

- [ ] **RP-004 — Resume the same crisis.** Depends on RP-003. [A2](SPEC.md#acceptance), [save behavior](SPEC.md#interface-and-saves).
  - Introduce `crates/session` for order history, the turn boundary and versioned local saves. Move lab orchestration there; leave path and economy rules in `sim`. Add resume and replay to `crates/lab`, and an interrupted-write case in a private temporary directory.
  - Check `cargo test -p lab --test resume`: reload after step 2, compare each subsequent event and state with uninterrupted play. A changed order reports the first divergent action. A damaged file, incompatible content identity or failed replacement preserves the active session and previous good save. Re-querying a restored city pays nothing.

- [ ] **RP-005 — Give a rival a reason to change plans.** Depends on RP-004. [A4](SPEC.md#acceptance), [rival rules](SPEC.md#computer-rivals).
  - In `crates/sim` make a transit purchase and funded bypass construction legal for **either** controller, with costs, duration and affordability. Add `crates/rivals` and integrate it via `crates/session`. Supply `scenarios/transit-choice.json` with a workshop that would lose four coins per settlement, an affordable right costing two for three settlements, and a bypass costing six that takes one settlement to finish. Vary the asking price to twenty, available funds, remaining contract duration and known construction options.
  - Check `cargo test -p lab --test transit_choice`: a solvent rival protecting three remaining payments buys cheap access, builds rather than overpays when the toll rises, and does neither if no remaining benefit justifies the expense. Compare net benefit after missed income. Concealed forces cannot change the order. Trace the alternatives; reload before choosing and require the same order. Never select by fixture ID.

- [ ] **RP-006 — Put the decision on the Linux map.** Depends on RP-004. [A1, A7](SPEC.md#acceptance), [interface](SPEC.md#interface-and-saves).
  - `crates/desktop`, original map symbols, native Nix dependencies and a locked development shell. Display a real session. Inspect B, preview and execute a change as the authorized controller, then inspect B as its owner in a separate scenario view. Do not add a player-switching mode to the campaign. Route overlays and impact labels come from actor observations, not omniscient fixture data.
  - Check `cargo test -p desktop --test passage_view` for selection, keyboard and pointer parity, duplicate input during processing and focus. Launch the Linux window, exercise the passage sequence and save/resume. Measure label bounds, hex selection and visible route endpoints at the smaller target resolution. Record driver and capture evidence. Lab tests alone cannot close this task.

- [ ] **RP-007 — Bound the cost of a busy frontier.** Depends on RP-005 and RP-006. [A4, A7](SPEC.md#acceptance), [hardware targets](SPEC.md#hardware-and-performance).
  - `crates/lab` scale fixture and timings; `crates/desktop` dense view. Use a reproducible 80 × 50 synthetic map with eight empires, branching roads, active contracts and changed rights. Compare unaffected queries with a single closure and simultaneous interruptions. Keep timing data out of deterministic state.
  - Check `cargo test -p lab --test network_scale` for agreement with simple independent reachability on small cyclic cases. Record a release-mode sample for route work, rival candidates, pan time and memory on named hardware. Identify the dominant cost and decide whether caching is warranted. This is an early risk check, **not** the late-campaign hardware gate.

- [ ] **RP-008 — Review the shared rule boundary.** Depends on RP-007. Review the recorded revision interval against [A1, A2, A4 and A7](SPEC.md#acceptance).
  - Follow one closed pass across simulation, rival observation, save, command-line report and UI. Look for privileged reads, extra payouts, unguarded mutation and persistence of derived state. Reproduce any discrepancy with the smallest saved input. Resolve defects or record the exact blocker, owner and next action. Record the reviewed endpoint, expand the next checkpoint into runnable tasks and reconcile future dependencies.

## Remaining campaign — required before the first playable release

These are outcome groups, not optional expansions. Detail each into fresh-session tasks when its inputs are stable. Include rival decisions, player controls, replay cases and original content in the task that introduces each rule. Keep a long-running seeded history as a development target from the first world onward; do not finish a short game and retrofit eras later.

### World and time

After RP-008. [Round flow](SPEC.md#how-a-campaign-runs), [economy](SPEC.md#economy-and-development), [discoveries](SPEC.md#discoveries) · A2–A4.

- Select the researched roster and source ledger. Produce distinct legal starts, seeded terrain, fog, exploration and founding. Verify rejected seeds are bounded, hostile hidden changes are invisible and moving the seat never moves a founding site.
- Design the whole original research graph and its historical ranges before filling in balance. Validate missing references, cycles, unreachable alternatives, prerequisites trapped behind imports and orphaned unlocks. Exercise the basin/pass choice, zero research, switching, isolation, adoption and simultaneous completion.
- Deliver growth, work, local needs, settlement, resources, institutions, law and treasury commitments. Use seeded runs to reach power and communications by legal decisions without requiring conquest. Track idle rounds, stalled research and AI spending failures.

### Contested networks

Requires world, economy and observations. [Foreign affairs](SPEC.md#foreign-affairs), [combat](SPEC.md#campaigns-and-combat), [rivals](SPEC.md#computer-rivals) · A1–A5.

- Implement port and rail routes, trade and research agreements, relationship memory, independent powers, patronage, religion, cultural exchange, limited intelligence and counterintelligence. Exercise a deal that becomes unaffordable, a broken pledge, failed sabotage, a lost port and local retention of a borrowed skill after training.
- Deliver land and sea operations, tactical movement, withdrawal, siege, occupation, liberation and seat loss. Exercise bottlenecks, a revealed ambush, interruption of maritime supply and abandoning a failing operation. Test war, peace and expiring foreign rights together.
- Deliver assembly sessions and contested public works. Verify voting, abstention, embargo expiry and independent decisions. Trace one corridor through every change without contradictory ownership or duplicated benefits.

### Race to the finish

Requires all interacting systems. [Endings](SPEC.md#endings), [fairness](SPEC.md#computer-rivals), [saves](SPEC.md#interface-and-saves) · A2–A6.

- Land each path with visible progress, legal counterplay and rival pursuit. Test an early finish, human loss, tied votes, simultaneous qualifiers, elimination, terminal reload, round 400 and shared placement. Record a reproducible winning play sequence per path rather than setting a victory flag in a fixture.
- Run paired seeds with starting positions rotated, no secret subsidies and variations in map connectivity. Compare achieved paths, stalled empires, time to modern capability and turns spent managing individual forces. Set disclosed difficulty modifiers only after the equal-rules baseline. Preserve early wins while tuning for long contested games.

### Linux release gate

Requires every previous group. [Acceptance](SPEC.md#acceptance) · A1–A7.

- Prove a complete offline game via the desktop, from new world through a late reload to results, including each required system. Check keyboard-only orders, all mutation guards, missing/corrupt files, layout and asset provenance. Package a Linux build usable without development tools or external game content.
- Obtain a named integrated-graphics laptop. **Hardware sign-off blocked until that machine is available.** Measure the specified late saves, memory and map frames. Retain the exact replay inputs and build identity. A faster development machine cannot waive the gate.
- Review the integration interval since the previous recorded review for information leaks, snowballing, save compatibility, path reachability, premature endings and performance regressions. Record evidence per acceptance row, address findings and present a playable campaign for owner feedback.
