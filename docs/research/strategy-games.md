# Lessons from Vox Populi

This page holds evidence about Vox Populi and what we learned from it. [Parity](../PARITY.md) decides what we match, and the [spec](../SPEC.md) owns our rules.

**Recommendation:** give a rival a durable ambition, but let a concrete setback change what its cities build, what it researches and what it will pay for. Test that chain of decisions before adding more content. A country cut off from its workshops is a better test than asking whether the AI wins against itself.

## Evidence and limits

Research snapshot: 2026-12-25. The [project maintainers](https://github.com/VoxPopuliTeam/Vox-Populi#what-is-vox-populi) distinguish the SDK-based Community Patch (core, fixes and AI) from Vox Populi (wider rules changes) and the optional interface. The [installation and feature guide](https://forums.civfanatics.com/threads/what-is-vox-populi-%E2%80%93-how-to-install.528034/) identifies [5.5.1, released December 8](https://github.com/VoxPopuliTeam/Vox-Populi/releases/tag/Release-5.5.1), as stable. Implementation links below refer to that tag, not the moving development branch. Counted data rows and inspected code paths, not live matches. Flags, other mods and base data can change behavior. These are observations, not an attribution of every feature to the mod or evidence for a particular win rate.

## Licence boundary

We match how systems work. We do not copy how they are written.

- Vox Populi's [licence file](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/License.rtf) applies GPL version 3 and adds that it is "never to be distributed for resale". Its game library builds on the official Civilization V SDK, and it needs the commercial game to run. The base game's code, data, text and art belong to its publisher.
- Do not copy code, data tables, names of invented things, descriptions, icons, maps or audio from either. Historical names and facts are free to use, from our own sources.
- Read source to learn a rule's shape and purpose, then write our rule in the spec and implement from the spec. Set numbers from our [pacing targets](../SPEC.md#pacing) and playtests.
- This is a working rule for contributors, not legal advice. Get some before selling or widely distributing the game.

## What the base game designers learned

[Jon Shafer on map design](https://www.gamereactor.eu/jon-shafer-on-civilization-v) describes shared edges as a way to make movement around obstacles legible. He also notes the pacing cost of having more individual moves to make. In [another design interview](https://www.gamedeveloper.com/audio/building-i-civilization-v-i-) he connects independent cities to the desire for deeper diplomacy. The [Firaxis postmortem, “one unit per tile” discussion](https://www.gamedeveloper.com/design/classic-postmortem-firaxis-i-civilization-v-i-) identifies a cost: tactical play consumed design effort and the time required to produce consistently competitive AI was underestimated.

**Implication:** test congestion, defense, retreat and access treaties together on a narrow frontier. A pathfinder that reaches an unoccupied tile does not prove an army can traverse the pass, or that managing it stays enjoyable.

## What the mod actually does

### Rivals make decisions at different timescales

- **Ambition.** [Grand strategy](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvGrandStrategyAI.cpp#L240-L424) guesses rivals' objectives, checks which goals are available, blends personality and changing conditions, favors continuity and discounts contested pursuits. Switching goals flags city roles for reconsideration. This is not just a more aggressive unit controller.
- **Economic response.** [Economic strategies](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvEconomicAI.cpp#L505-L749) check prerequisites, expiration, review intervals and minimum commitments. Triggers include inadequate scouting, food, cash and excessive forces. [City specialization](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvCitySpecializationAI.cpp#L303-L375) also responds to events such as a new siege. Slow strategic changes and immediate emergencies can coexist.
- **Settlement.** [Site evaluation](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvSiteEvaluationClasses.cpp#L439-L478) considers nearby food and production, among other outputs. [Chokepoints, canals and exposure](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvSiteEvaluationClasses.cpp#L718-L775) affect strategic value. The best local harvest and the best border position need not coincide.
- **Diplomacy.** [Stored relationship state](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvDiplomacyAI.cpp#L466-L521) distinguishes opinion, strategic and outward approaches, trade interests, war progress and peace terms. [Deal evaluation](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvDealAI.cpp#L602-L719) checks what can be traded and handles peace separately from ordinary bargaining. A friendly partner can have a specific reason to refuse.
- **Campaigns and battles.** [Operations](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvAIOperation.cpp#L832-L879) respond differently to losses while recruiting and while marching. [Local posture](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvTacticalAnalysisMap.cpp#L397-L526) considers territory, ranged threats and neighboring fronts. [Tactical execution](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvTacticalAI.cpp#L709-L785) separates urgent actions, fighting, reinforcement and idle forces. An army needs a way to abandon a bad objective as well as to select one.
- **Difficulty.** [Difficulty data](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/Difficulty/DifficultyChanges.sql#L48-L156) combines event rewards, difficulty and era, including city foundation and conquest. This is a separate lever from planning quality. It does not establish the AI's visibility rules.

### Research is a graph, not a shopping list

The [prerequisite data](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/Tech/TechTreeSweeps.sql#L1-L171) replaces the relationships and sets display coordinates separately. Counting distinct pairs in the prerequisite insert before the coordinates gives **163 links; 66 of the 81 destinations have multiple prerequisites**. Destinations exclude roots without incoming links; this is not a count of all technologies in a running game. Convergence is common: taking one branch does not remove the value of the others.

[Cost changes](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/Tech/TechCostSweeps.sql#L1-L32) derive costs from horizontal position. [Unlock changes](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/Tech/TechChanges.sql#L56-L130) affect mobility, commercial reach and diplomacy as well as production. This makes a seemingly administrative discovery valuable when geography changes. For our game, moving a label in the UI should **not** change the economy.

[Research choice](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvTechAI.cpp#L79-L170) brings together leader preferences, local circumstances, special advantages and strategy, then considers feasible choices. [Prerequisites and cost](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvTechAI.cpp#L274-L397) show bounded look-ahead and distinguish time spent researching from a free choice. Zero science is a real boundary case. [Policy choice](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvPolicyAI.cpp#L123-L240) separately weighs opening and finishing branches; research need not carry every long-term decision.

### Systems create opportunities for each other

| Evidence | Strategic tension |
| --- | --- |
| [City connectivity](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvCityConnections.cpp#L362-L568) checks blockades and mixed routes; [builders](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvBuilderTaskingAI.cpp#L847-L918) consider work needed and connection value, including requests from small powers. | A useful road can be a political investment, not just a movement shortcut. |
| [Trade parameters](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/DefineChanges.sql#L407-L426) connect commerce to resources, influence and science. [Corporate rules](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/Corporations/CorporationChanges.sql#L13-L121) link resource concentration to benefits at trading destinations. | The value of a distant partner can grow over time. A runaway exporter is also a balance risk. |
| [Army supply settings](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/DefineChanges.sql#L169-L194) couple excess force size to growth and production. | Supports an opportunity cost for militarization. We adopt this limit in place of the physical resupply rule in our earlier draft. |
| [Religion](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvReligionClasses.cpp#L551-L590) can cross distance through trade. [Espionage](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvEspionageClasses.cpp#L776-L844) distinguishes travel, diplomatic work and counterintelligence. | Openness moves more than money; assigning a scarce envoy has a defensive cost. |
| [City-state requests](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/Minors/MinorQuestChanges.sql#L1-L88) distinguish contests from individual requests. [Assembly sessions](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/WorldCongress/CongressChanges.sql) and [resolutions](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/WorldCongress/ResolutionChanges.sql) change with development. | A relationship formed early can matter later for a different reason. |

### Isolation is a happiness cost, and passage is all or nothing

Connections through a rival's land [need open borders](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvAStar.cpp#L2418-L2465); city-states only need peace. An unconnected or blockaded city [adds 0.34 unhappiness per citizen](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvCity.cpp#L21504-L21545) and loses connection gold. It still uses the empire's resources, because an improved resource [joins the empire's total](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvPlayer.cpp#L38734-L38754) without a connection check. That leaves room for our twist: sell passage link by link, and make isolation cost access to shared resources. [Passage and isolation](../rules/passage.md) has the rule.

### Votes for a diplomatic win can be earned alone

The [required total](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvGame.cpp#L5696-L5780) grows with the number of empires and city-states. With eight and 16 alive, the formula gives 45. [A player's votes](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvVotingClasses.cpp#L4046-L4240) come from membership, hosting, allied city-states, wonders, diplomats, religion and policies. Rivals fight over the sources instead of being asked to vote for their own defeat. Our earlier draft gave one vote per polity and needed 11 of 16, so a player holding all eight independents still needed two rivals to concede.

### Accounts settle one player at a time

Each player's cities, research and treasury [resolve when that player's turn begins](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvPlayer.cpp#L34529). Two players therefore never finish a wonder at the same instant. We adopted this instead of settling every empire at once, which needed a tie-break for each contested thing.

### Pacing evidence

Thin. The mod's files at this tag do not set a turn limit; 500 turns at standard speed appeared only in a search excerpt whose page refuses automated reading. In a [2018 player thread](https://forums.civfanatics.com/threads/vox-populi-statistics.627819/), two people mention science wins around turns 270 to 300, without stating the game speed. Our pacing table is therefore a design target. The [base game's standard map](https://civilization.fandom.com/wiki/Map_(Civ5)) is 80 × 52 with eight players and 16 city-states.

## What to test here

These are design inferences, not claims about the reference games:

1. Compare identical frontiers with an open pass, a closed pass and a known bypass. Look for a change in the rival's plan, not just its income. Change an **unseen** bypass separately: that must not affect the plan.
2. Compare research paths on a landlocked map and a navigable estuary. Count wasted research, stalled queues and useful unlocks that were never deployed. An attractive destination should make an otherwise weak prerequisite worth taking.
3. Follow one treaty from offer through expiry, including a turn when an ally becomes a victory threat. Explain refusals through interests and commitments, not a generic relationship number.
4. Compare outcomes by starting position, seat, civilization and strategy on equal rules. Log time per subsystem and human decisions per round. A faster AI that gets trapped in a pass or an economy that always rewards isolation fails the design goal.

**Still empirical:** fair difficulty, congestion, enjoyment, acceptable waits and the frequency of early endings. Source inspection cannot establish those. Use [the campaign checks](../SPEC.md#acceptance) and recorded playtests rather than importing balance values.
