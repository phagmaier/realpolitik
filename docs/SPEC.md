# Realpolitik — a historical game of connected empires

You can dominate the valley and still depend on someone else's bridge. Lead a historical society from first settlement into modern industry and communications on a generated world. Build cities that can stand on their own, decide which discoveries to share and choose when a neighbor is worth more as a partner than as conquered territory.

## Campaign contract

**Owner decisions.** One human against seven computer empires. Offline, Linux desktop, ordinary integrated graphics. No multiplayer, hotseat, online services, external game installation or dedicated graphics card. The first playable release is the **full campaign**, not a demo, short scenario or early-era game. Agents can use smaller fixtures and headless games as internal checks; none substitutes for that release.

- Standard world: roughly 4,000 hexes, historical societies with original capabilities, generated geography, independent powers. Aim for 300–400 rounds in a contested game, from early settlement through modern technology. A win takes effect as soon as earned, even in an earlier age.
- Include exploration, expansion, city management, strategic resources, trade, science, government, culture, religion, diplomacy, espionage, warfare, independent powers, international politics and distinct victory paths **in that first campaign**. Rivals must play every system, not just move armies.
- The defining choice is **reliance on a network versus local resilience**. Build links and negotiate rights, not individual shipment itineraries. Losing access matters without automatically destroying a city. Normal rivals have no hidden advantages. Harder settings may grant declared economic bonuses, never privileged information.
- Original rules, research graph, faction abilities, visual design, text, maps, art and audio. Use historical facts and familiar strategy concepts, not a reproduction of another game, its UI, progression tables or mod. Record provenance for contributed assets and historical claims. [Research](research/strategy-games.md) explains the lessons behind the plan.

**Delegated decisions.** The concrete design below, tuning targets and [technical direction](adr/0001-headless-rust.md) are agent choices within those constraints. Agents can revise them on evidence, recording the reason, updated acceptance examples and affected [tasks](TASKS.md). Bring changes to the owner decisions back for approval. [Terms](GLOSSARY.md) distinguish a round from a turn, an empire from its historical society and access from ownership.

## How a campaign runs

Choose a society, difficulty and optional seed. Show the society's strengths and limitations, disclosed modifiers and victory conditions before starting. Generate an 80 × 50 world with varied land, coast, water, passes, productive basins and resources. Start eight distinct empires and eight independent powers. Each empire chooses its first settlement from viable local sites. Provide a scout and a founding party. No elimination before founding for lack of a city. A founding party cannot be attacked before its first settlement; require a legal founding choice on its first turn.

Validate every start: more than one legal founding site, local food and production, a way out, no overlap with another starting area, and a route to contact others using attainable movement technology. Reject unsolvable layouts within a bounded generation budget; report the seed and failure without losing the previous campaign. Do not require an imported resource to develop the only means of reaching it.

1. **Open the round.** Expire dated rights and effects together. Refresh movement, observations, alerts and proposals. The human acts first, then other empires and independent powers in stable seat order fixed at setup. Skip eliminated actors. Each gets one turn per round.
2. **Act.** Inspect local conditions and known foreign activity. Give orders for cities, research, movement, deals and government in any legal sequence. Show costs, prerequisites, expected consequences and uncertainty. Validate and apply each accepted order once, update affected routes and visibility, then check victory. Invalid orders give a useful reason without spending resources or advancing time.
3. **End turn.** Show unresolved decisions and allow explicit idle or hold orders. Explain mandatory choices that prevent ending. Once confirmed, block further player orders, including keyboard shortcuts and repeated confirmations, until control returns. The map and public log remain inspectable. Rival offers wait for the recipient's next turn; do not block processing on modal dialogs.
4. **Settle once.** After the last actor, compute output and exchanges from the same pre-settlement state. Apply expenses, growth, production, learning, influence and replenishment together. New completions affect the resulting map and next production period, never a second payout in this one. Resolve scheduled votes, check victory, then apply the final-round rule if needed. Otherwise show a concise account of changes before the next human turn.

A stable seat order here means actor slots, not the current locations of capitals. Disabling animations changes neither execution nor decision quality.

## Connections

[Passage and isolation](rules/passage.md) owns path selection, interruptions, automatic recovery and the worked `closed-pass` example. A route can combine roads, rail and port links. Control, construction, war, blockade, sabotage and treaties all affect the same service check. Offer a before/after overlay for a proposed change. Selecting an isolated city must answer **what stopped, what still works, who can reopen the route and what could bypass it**.

An empire's first city is its seat. If lost, move the seat immediately to its most populous surviving city, breaking ties by stable city ID. Recompute service before the next order. Loss of the last founded city eliminates the empire, cancels its outstanding deals and orders, and removes its forces. Founding sites persist. No manual capital hopping to reset service during a turn.

## Economy and development

- **Cities.** Work nearby land or assign residents to workshops, schools and civic institutions. Food feeds and grows the city; work completes a local queue; research advances a local project; taxes and contracts fund a common treasury. Show the marginal change when moving a resident. Use sensible automatic assignments with player locks and reusable priorities. Reserve tiles to one city at a time. A normal round should not require reopening unchanged cities.
- **Expansion.** Train new founding parties, improve land and build infrastructure at a real production cost. Distant settlements cost administration and protection. Unmet local needs reduce cooperation and output; show causes and remedies, not a single unexplained penalty. Distinguish a local food shortage from loss of passage. Specialization should pay more while connected, but leave a reason to train a remote workshop locally.
- **Scarcity and trade.** Local materials support equipment and construction; a working network and actual contract can supply imports. The same limited stock cannot be promised twice. Show destination, duration, price, dependencies and cost of interruption. Losing a required input pauses further work, not completed units. Pay upkeep before discretionary spending. If funds run short, suspend unaffordable optional expenses in displayed priority order; no negative purchases, invisible borrowing or dead end that prevents ending the turn.
- **Government and culture.** Public institutions produce civic support. Spend it to enact or replace standing laws, with an enactment cost and visible winners and losers. A transport subsidy and local autonomy should favor different city patterns. Patrons fund schools, works and exchanges; foreign audiences can adopt another society's cultural practices without changing ownership or religion.
- **Historical identity.** At least eight researched, selectable societies. Each has a distinct economic or institutional opportunity and a trade-off, an original visual identity and a viable route to peaceful and military success. Do not assign fixed national behavior. Pair every capability with an example of when it is *not* the best move.

## Discoveries

Invention and adoption are separate. Choose an empire-wide research priority with optional city overrides. Cities contribute work locally to eligible research. The first city to complete a discovery learns it permanently; connected cities may borrow it immediately. A second city can finish local adoption at reduced work while connected. If cut off, it retains invested progress but must meet the full independent cost without borrowed support. Never revoke a completed local practice. An isolated city can continue its own research without permission from the seat.

- Use an original directed acyclic graph. Each entry names prerequisite groups (all groups required, any member within a group), local effort, effects, and unlocked orders or projects. No cost derived from drawing position. Show unmet prerequisites, alternative routes, remaining effort and estimates at current output. At zero output show a stall and the reason, not a bogus completion date.
- A city must have access to prerequisites to start or continue a project. Preserve progress by project on a switch or interruption. Apply completion once; multiple cities finishing independently keep their local practices without multiplying global first-discovery rewards. No automatic sharing across a border without an explicit exchange agreement. Borrowed work cannot be re-exported. End an agreement without erasing locally learned skills.
- Cover early agriculture and craft, regional transport and record keeping, ocean exchange and experimental science, mechanization, then electrical networks and modern communications. These are historical ranges, not synchronized era gates. At each range include competing civilian, military and institutional opportunities, at least one later convergence and more than cosmetic improvements to existing actions. Modern rail, power and communications must change routes, production and intelligence respectively.
- **Original example:** develop measured flow for irrigation or standard gauges for workshops. Either opens surveying; surveying together with kiln firing enables lined canals. Gauges plus a second line of work in precision boring can instead open tunnel construction. Test the choice with a thirsty basin and a blocked industrial pass. No starting location should permanently lock a society out of the modern economy.

## Foreign affairs

- **Contact and memory.** Exploring reveals terrain and visible actors. Outside current sight show dated knowledge, not live troop movements. Diplomatic contact enables bounded offers for passage, goods, research exchange, peace and joint defense. Show commitments and known grievances. A rival can value a trading partner yet refuse transit that would expose its seat. Remember honored and broken promises.
- **Deals.** Both parties must still be eligible and able to pay when accepted. Revalidate the complete proposal; stale offers expire with an explanation and no partial transfer. Renouncing rights affects users immediately and damages trust as disclosed. War suspends peaceful transit between belligerents and terminates incompatible agreements. Peace does not resurrect old concessions.
- **Independent powers.** Each controls a settlement, can protect its territory, grant passage, solicit competing infrastructure or defense commitments and vote on its interests. A fulfilled pledge can secure access; a broken one can lose it. Neither a permanent vote sale nor a passive bonus tile. Capture removes its vote and changes passage; liberation restores independent decision-making.
- **Religion.** Communities support traditions with social effects chosen at founding or adoption. Patrons can sponsor outreach or support pluralism. Exchanges spread belief along active connections; local adherence persists when a route closes. Show which communities changed, why, and how tolerance or competing institutions respond. Religious affiliation alone never transfers a city.
- **Espionage.** Assign limited personnel to collect dated intelligence, disrupt a surveyed link temporarily or guard a city. Show time, exposure risk and possible diplomatic consequences. Counterintelligence can prevent disruption. An exposed operation creates evidence, not knowledge of every enemy order. Expiry repairs only that disruption, not missing infrastructure or withdrawn rights.
- **Assembly.** Once a majority of the original empires have mutual diplomatic contact, hold regular sessions. Eligible empires and independent powers propose, negotiate and vote on time-limited measures such as a protected corridor, embargo or joint public works. Announce the electorate, threshold, beneficiaries, duration and resulting restrictions. A tie fails. Expiry removes only the measure's effects. A route still needs a physical link and cannot cross an active blockade.

## Campaigns and combat

Use a shared hex map, terrain costs, limited movement, lines of sight, land and naval formations, ranged support, defended settlements and sieges. A formation is a field force with attached support, not a pile of independently ordered units. One field formation ends a move on a hex. Preview reachable cells, known threats, expected losses and supply. A surprise obstruction stops movement at the last legal cell; pay only for movement actually made and report what was encountered, not hidden details beyond sight.

An army draws stores from a designated serviced city within its logistical reach. Marching and combat consume stores. Exhaustion reduces offensive reach; it never prevents retreat or destroys a force solely for losing a route. An exhausted army can be relieved or withdraw. Fleet blockades can sever a shipping lane. Occupying a junction is different from owning a city. A siege must break defenses and commit an occupying force to transfer control. Occupation costs administration and invites diplomatic consequences; withdrawal, negotiated peace and liberation are real alternatives. Show changed ownership, supply, commitments and victory progress together.

## Computer rivals

One local planner plays each rival from its own observation and dated memory. The normal game uses identical legality, costs, visibility, movement, settlement and victory tests for people and rivals. Leaders have different priorities, not secret map access. If a harder preset adds income, disclose the exact amounts, triggers and recipients before starting and in the ledger. No adaptive hidden bonuses. No cloud inference or GPU required.

- Choose an achievable long-term goal and reconsider it when evidence changes. Prefer continuity over oscillating on small differences. Translate it into research, city roles, access negotiations and operations. Price an alternative by the work, resources, time and exposure it costs. Include the value of downstream unlocks when considering a prerequisite.
- Replan locally when a route fails, a siege starts or a rival nears victory. Compare bargaining, building, self-sufficiency and force. Reserve commitments before dispatching troops; abandon a failed campaign, retreat and avoid endlessly blocking friendly formations. React to the same threat from another AI as from a human.
- A developer trace identifies the actor, observation, goal, alternatives considered, decisive factors, chosen legal order, bounded work used and reason for changing plans. Normal play shows only observable reasons and events. A trace must never alter a result or disclose another empire's intent through the player UI.

## Endings

Every empire may win immediately once a condition holds. No modern-era gate, mandatory victory declaration or extra countdown. Initial thresholds below are delegated tuning values. Display the live requirements from the same rules that award victory. Public standings disclose accomplishments, not hidden positions or secret projects.

| Path | Initial condition | Counterplay |
| --- | --- | --- |
| Knowledge | Complete three different research programs, each demonstrated by a working application in two distinct environments and independently verified by a foreign institution. | Compete for verification partnerships or interrupt access before the proof. |
| Cultural | Become the leading adopted cultural tradition, with an absolute majority of local support, at five other empires' founding sites. | Invest in local institutions or competing exchanges. |
| Diplomatic | Secure a charter by at least two thirds of the living electorate, including a majority of living independent powers if any remain. One vote per polity, abstentions count in the denominator. | Offer a competing compact or make the terms unacceptable. |
| Strategic control | Hold and service six distinct empire founding sites, including one's own, or be the only surviving empire. | Break the occupier's links, liberate a site or take its home city. |

Apply after each atomic order and settled batch. If several empires qualify in the same batch, use the final standings among those empires only. Award all achieved paths to the winner. At the end of round 400, if no path succeeded, rank surviving empires by summed placement in living standards, locally mastered discoveries, foreign cultural support and serviced founding sites. Use ordinal ranks (first is 1; equal values share rank), lowest sum wins. Exact ties share the result. Elimination of the human ends play with a defeat report even if the surviving rivals have no winner yet. Freeze the result, show the decisive change, standings and campaign history, and reject further play orders.

## Interface and saves

Native desktop, readable 2D atlas rather than a 3D terrain flyover. Pan, zoom, select hexes by pointer or keyboard, switch supply, commerce, political and knowledge overlays, inspect a city, trace a route and jump from alerts to causes without losing context. Distinguish ownership and route state by symbols or patterns as well as color. Label actionable controls. Show actionable decisions first; do not require dismissing one dialog per event. No selected prototype; the pass scenario is the interaction reference.

Save locally at human decision boundaries, including after an order. Autosave at the start of each human turn. Preserve the prior good save on interrupted writes. Guard all world mutations during save, load and rival processing. A failed or incompatible load identifies the problem, keeps current play intact and never silently regenerates a world. A resumed campaign must produce the same events, rival decisions and result for the same remaining player orders. A completed game reopens on its report. No account or network access required.

## Hardware and performance

Targets to demonstrate, **not measured results**. Reference class: x86-64 Linux, four modern laptop CPU cores, 8 GB system RAM, integrated Intel or AMD graphics, no discrete GPU. Test a release build offline at 1366 × 768 and check layout at 1920 × 1080. Record CPU, graphics adapter, driver, display backend, resolution, build, scenario and seed. A high-end desktop or software renderer alone cannot certify the target.

- Collect at least 20 late-game waits from representative saved positions after round 250 with all eight empires active, populated trade routes and contested fronts. Time from End Turn confirmation to usable human input, including settlement, AI, autosave and mandatory presentation. Exclude deliberate player reading and optional animation delays. Nearest-rank p95 under 5 seconds. Report median, p95, slowest and per-system costs.
- While panning a dense region with a route overlay, target p95 frame time at most 33 ms over 10 seconds. Confirm labels, focus and hit targets fit the smaller screen. Bound peak process resident memory below 2 GiB during the same campaign. The command-line simulation needs no display server, graphics device or network.

## Acceptance

| Check | Required observation |
| --- | --- |
| A1 · One pass | [All passage cases](rules/passage.md#fixture-closed-pass) agree in the lab and on the map. Preview and invalid orders never advance time or leak hidden information. |
| A2 · Durable history | Resume before a closure, a vote and a victory. The same remaining inputs give the same event sequence, rival choices and ending. A damaged save and an interrupted write preserve the last good game. |
| A3 · Whole campaign | Start any society on a valid generated world. Demonstrate a legal campaign from founding through powered industry and modern communications without skipping ages, debug grants or a forced early ending. Changing geography alters a sensible research and settlement choice. |
| A4 · Fair opposition | Two worlds with identical observations and memory but different concealed armies produce identical decisions. A known cheap bypass, a worthwhile treaty and an untenable siege produce different, explained responses. A rival can pursue and complete each win path and counter a visible impending win. |
| A5 · Interacting systems | An independent port, sponsored tradition, covert operation, law change and assembly decision each affect a real choice. Trace effects and expiry through a contested route. Resolve a blockade, retreat, conquest, seat transfer, peace and liberation without double payment or stranded control. |
| A6 · Finality | Exercise each path, an early win, last-city defeat, overlapping qualifiers, tied vote, exact score tie and the round limit. Stop at the decisive boundary without another AI move. |
| A7 · Player readiness | Play the loop from setup to results through the Linux interface, including save/resume, with all systems accessible. Meet the hardware gate and retain reproducible evidence. No short fixture, automated match or benchmark alone constitutes release. |

## Open evidence and exclusions

No unresolved owner choice blocks the first task. Agents must still select and source the historical roster, design the full original discovery graph, set costs and document a reference laptop. Determine balance from seeded campaigns and human play: how often do games end before modern developments, how much late micromanagement remains, and does closing a corridor offer several credible responses? If early wins dominate, tune effort and counterplay, not a hidden era lock. Keep performance unverified until measured on appropriate hardware. Other platforms, additional map sizes, a public mod SDK and 3D presentation are outside this release; multiplayer is outside the project.
