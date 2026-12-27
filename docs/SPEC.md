# Realpolitik — a historical empire game in the tradition of Vox Populi

Lead a civilization from its first city to the space age on a generated hex map, against seven computer empires that play every system you do. The model is Civilization V with the Vox Populi mod: many interlocking systems, meaningful trade-offs in each, and rivals that compete to win. Its own twist is the network. Roads, ports and passage rights tie an empire together, and a rival who closes a pass can cut a city off from everything the empire shares.

## Campaign contract

**Owner decisions.** Changing any of these needs the owner's approval.

- **Direction (2026-12-25).** Match Vox Populi's systems, depth and pacing, with original content. Route dependence is a signature feature, not the core. This replaces the earlier contract, in which route dependence was the defining choice and reproducing another game's rules was excluded. [Vox Populi parity](PARITY.md) lists every system and whether we match, adapt or skip it.
- **Feel and look (2026-12-25, after [build 1](evidence/owner-build-1.md)).** Aim for the overall feel of Civilization V with Vox Populi, not only its depth. Keep the 2D historical atlas, but make the world in it alive, distinctive and immersive rather than a working board-game prototype. Never trade away readability, accessibility, performance or a clear difference between terrain, ownership, units and improvements.
- One human against seven computer empires. Offline, Linux desktop, ordinary integrated graphics. No multiplayer, hotseat, online services, external game installation or dedicated graphics card.
- The first playable *release* is the full campaign, not a demo, short scenario or early-era game. The owner plays internal builds at every milestone; none of them counts as that release.
- Standard world of roughly 4,000 hexes. Aim for 300–400 rounds in a contested game. A win takes effect as soon as it is earned, even in an earlier age.
- Rivals play every system, not just armies. Normal rivals have no hidden advantages. Harder settings may grant declared economic bonuses, never privileged information.
- **Reference machine (2026-12-25).** Performance is judged on [the owner's laptop](#hardware-and-performance).
- **License (2026-12-25).** [MIT](../LICENSE) for code and original content. The owner does not plan to sell the game and welcomes reuse. Dependencies and contributed assets need permissive terms; do not add noncommercial or share-alike material.
- Original code, names, text, maps, art, audio, technology graph, civilization abilities and number tables. Matching how a mechanic works is intended; copying its expression or data is not. [Research](research/strategy-games.md#license-boundary) explains the boundary. Record provenance for contributed assets and historical claims.

**Delegated decisions.** Everything below, including all numbers, is an agent choice within those constraints. Revise it on evidence, recording the reason, the updated acceptance example and the affected [tasks](TASKS.md). Architecture lives in the [decision records](adr/0001-headless-rust.md) and terms in the [glossary](GLOSSARY.md).

## Content targets

The release needs this much original content. The Vox Populi column gives scale where the mod's files show it.

| Content | First release | Vox Populi 5.5.1 |
| --- | --- | --- |
| Technologies | 80 across 8 eras | 82 |
| Playable civilizations | 8, each with one ability and three unique units, buildings or improvements | 43, four unique components each |
| City-states | 16 in play, drawn from at least 24 identities of five types | Five types |
| Policy trees | 9 trees of an opener, five policies and a completion bonus | 9 |
| Ideologies | 3, with 16 tenets each in three tiers | 3 |
| Beliefs | 50: 14 pantheon, 10 founder, 14 follower, 6 enhancer, 6 reformation | Same five kinds |
| Units | 75 standard types, plus uniques; 60 promotions | About 120 unit classes named in data |
| Buildings | 75 buildings, 12 national wonders, 36 world wonders | About 180 building classes named in data |
| Resources | 6 strategic, 24 luxury, 10 bonus; 12 natural wonders | About 55 |
| Later systems | 8 corporations, 18 congress resolutions, 14 city-state request kinds, 10 spy missions | 8 corporations |

Vox Populi counts taken from names in its data include internal entries, so read them as scale, not as a quota. Add civilizations after the systems work; they are data once [effects](adr/0002-content-effects.md) exist.

## How a campaign runs

Choose a civilization, difficulty and optional seed. Setup shows the civilization's strengths and limits, every difficulty bonus and the victory conditions. Generate an 80 × 52 [world](rules/world.md) with varied land, coast, rivers, mountains, climates and features, and [things to find](rules/finds.md) in it. Place eight empires, 16 city-states and the first barbarian camps. Each empire starts with a settler, a warrior and a scout.

The game opens on setup, which also lists the saved games. An empty seed draws a new one, and a running game shows its own. The same seed also deals the civilizations nobody chose and the [city-states' names](#city-states), so a seed and a rules file always give the same campaign. Until [RP-035](TASKS.md#identity-and-evidence) lets the player choose, it deals theirs too. A new game can also be started from within a running one, which goes on untouched until the new world exists.

Validate every start by the [start rules](rules/world.md#starts): three more legal city sites nearby, local food and production, two different luxuries within reach, a way out by land or sea, no overlap with another start, and another empire within a walk. Reject [unsolvable layouts](rules/world.md#when-no-world-fits) within a bounded generation budget; report the seed and failure without losing the previous campaign. Settlers cannot be attacked until their owner's first city exists or round 10 begins, so nobody is eliminated before playing.

### Round order

Actors take turns in a fixed seat order: the human, the seven rivals, the city-states, then barbarians. Each turn runs the same four steps.

1. **Settle.** The actor's own accounts resolve first: treasury, food and growth, production, research, culture, faith, tourism, great people, golden age progress, border growth, healing and movement refresh. New buildings and units appear now, ready to use. [City settlement](rules/settlement.md) owns the order and a worked example.
2. **Check victory.** See [endings](#endings).
3. **Act.** Give orders in any legal sequence. Each accepted order applies once, updates connections and visibility, then checks victory again. Refused orders give a useful reason without spending anything or advancing time.
4. **End.** Show unresolved decisions, such as an empty production queue or an idle unit, and accept explicit skip, sleep and fortify orders. Once confirmed, block further orders from every input until control returns. The map and log stay readable meanwhile.

After the last actor, the **world step** runs once: dated treaties and effects expire together, religious pressure spreads from one shared snapshot, city-state influence decays, barbarian camps act on their timers, and the congress meets if due. Then check victory and the round limit.

**Scripted openings.** The first seat is `world.actor` (default 1), followed by `world.rivals` in listed order. Each rival has an `actor` and optional starting `sources`. `world.civilization` and a rival's `civilization` name a content entry. A seat without one takes the next that no seat has chosen, in ID order. `world.city_states` follow the rivals; each names its `identity`, and `world.cities` must give it exactly one city and no settler. If there are more seats than civilizations, some share one and divide its list of names between them. Only the first of those has a city with the first name, and each runs out sooner. With `"computer": true` the planner plays that seat as soon as the seat before it ends its turn, and a script lists only the other seats' orders. Every unit belongs to a seat. `world.cities` can give a seat cities from the start, each with an `owner`, a hex, a `population` and `buildings`; the first one listed for a seat is its capital. They follow the ordinary rules on spacing, names and first territory. `land` adds hexes two or three away, as if the city had claimed them. Free workers from their buildings start at the capital. A tile can have a [road](rules/passage.md#laying-roads), and [passage rights](rules/passage.md#rights-by-order) can be listed too. Unit and city numbers are local to their owner: two settlers numbered 1 can found two capitals numbered 1. The lab supplies orders for every other seat. Ending a turn reports that seat's unresolved decisions and the incoming seat's settlement. With two seats, the first handoff stays in round 1; the second starts round 2. This keeps the [start-of-turn accounting](PARITY.md#empire-and-cities) and resolves competing claims in seat order.

**Ties.** Settlement is per empire, so two empires never finish something contested at the same instant. Whoever settles first takes a world wonder, a religion slot or a first-discovery bonus. Every other empire building that wonder stops at once and receives gold for part of its lost production. The earlier seat gains less than one round from this. Balance runs rotate seats to measure it.

## Cities

- **Yields.** Food, production, gold, science, culture, faith and tourism come from worked tiles, specialists, buildings, trade and effects. Every total opens into a ledger that names each source. All rules content changes yields through one [effects system](adr/0002-content-effects.md).
- **Citizens.** Each citizen works a tile within three hexes or fills a specialist slot, and eats two food. The governor assigns citizens by a chosen focus; the player can lock tiles and slots, and release them again. Before a citizen moves, show which tile gains one, which loses one, and the change in yields, growth and current production. A normal round should not require reopening unchanged cities.
- **Production.** One queue per city for units, buildings, wonders, projects and [conversion processes](rules/settlement.md#production). Preserve progress when switching. Beside every choice show its time and what it would change in this city, worked out by the rules that will apply it. Gold *invests* in a building to cut its remaining cost, once per building, rather than finishing it instantly. Gold can buy units, which arrive with no movement. [What gold buys](rules/treasury.md#what-gold-buys) sets the prices. Faith buys religious units and, later, great people.
- **Expansion.** Settlers cost production and one citizen, and need a city of at least four. Cities stand at least four hexes apart. Each city raises technology and policy costs and adds pressure on happiness, so both a small tall empire and a wide one must be viable. Later eras unlock settlers that found better-developed cities.
- **Names.** Every civilization has its own [list of historical city names](research/civilizations.md). The first city takes the first name; later ones follow in an order shuffled by the campaign seed, so that seeing a rival's city does not reveal how many it has founded. When the list runs out it starts again with "New" before each name, then with a number after it as well. Two things still show: a later name that there is a capital somewhere, and a "New" one that its owner has used up its names. Make lists longer than an empire is likely to need. No two cities in a game share a name. A city keeps its name when it changes hands.
- **Borders.** Stored culture claims the most valuable nearby tile. Gold can buy one immediately. Tiles belong to one city at a time.
- **Improvements.** Workers build farms, mines, plantations, camps, forts, roads and later railways over several rounds, and can be automated. Great people can build unique improvements. Improvements can be pillaged and repaired.
- **Wonders.** World wonders exist once per world, need a technology and often a site condition, and cost more for each one already owned from the same era. National wonders exist once per empire and need a building in several cities.

### First expansion

The [expansion and border references](PARITY.md#empire-and-cities) charge population on completion and let culture overflow. Use those timings so that changing a queue never costs a citizen and a rich city doesn't waste its last culture payment.

- A settler costs 36 production. Require four citizens to [queue one](rules/settlement.md#production); if growth or starvation leaves fewer than four at production time, pause training without losing progress or overflow. On completion release surplus locks just as after starvation. A worker costs 18. Both use the civilian slot. Place new civilians on the nearest visible, passable, free hex to the city, breaking ties by column then row. If none exists, hold delivery until the next settlement rather than probing fog. Unit orders identify a unit of the acting empire.
- Founding takes the center and unclaimed neighbors. Work and lock only owned tiles. After production, spend `8 + 4n` local culture for at most one unclaimed neighbor of the territory within three hexes of the center. Use the governor's ranking, counting science and culture too. Keep unspent culture. `n` counts previous claims after founding, including purchases. Buying a specific eligible tile costs `16 + 4n` gold, without spending culture. Resolve competing claims in city order.
- A worker moves and sees like a settler. On an owned, unimproved non-center tile, spend remaining movement to start a project. A farm on a plain takes two settlements and adds two food; a mine on a hill takes three and adds two production. The worker stays busy until the last refresh, then can move again. The tile changes after collection; the new yield first pays next settlement. A granted worker is an ordinary unit, not the record of payment. [Roads](rules/passage.md#laying-roads) follow the same order and timing, but may also cross unowned land and lie beside any improvement.

### Happiness

Happiness is one empire-wide percentage. Count happy citizens from buildings, luxuries, policies, religion and wonders, and unhappy citizens from unmet needs. The score is `min(200, happy × 100 ÷ unhappy) ÷ 2`, using whole numbers, and 100 when nobody is unhappy. Balance is 50. [The rules](rules/happiness.md) say who counts and by how much.

| Happy : unhappy | Score | Effect |
| --- | ---: | --- |
| 25 : 10 | 100 | Surplus fills the golden age meter |
| 12 : 10 | 60 | Surplus fills the golden age meter |
| 10 : 10 | 50 | None |
| 7 : 10 | 35 | Below 50: growth and settler training slow. At 35 or less: also lower yields and combat strength |
| 3 : 10 | 15 | At 20 or less: also rebels, and distant cities may defect |

Unhappy citizens come from:

- **Needs.** Each city compares its output per citizen with a [world median](rules/happiness.md#the-census) published every five rounds. A shortfall in food and production causes distress, in gold poverty, in science illiteracy and in culture boredom. The medians are public statistics for every empire, so showing them reveals no hidden information.
- **Local causes.** Religious division, starvation, pillaged tiles, occupation and [isolation](rules/passage.md#what-isolation-changes).

Show the cause and at least one remedy for each unhappy citizen. A city whose requested luxury arrives [celebrates](rules/golden-ages.md#celebrations) for ten rounds and grows faster. Each kind of luxury is new to a city only once.

### Golden ages and great people

- Surplus happiness and some effects fill the [golden age meter](rules/golden-ages.md). A golden age raises yields for ten rounds; each one makes the next cost more. One that begins during another follows on from it.
- Specialists, wonders and buildings earn points toward ten kinds of great people: writer, artist, musician, scientist, engineer, merchant, general, admiral, prophet and diplomat. Each kind keeps its own meter and rising cost. Each great person offers at least two uses, such as a lasting improvement or an immediate gain.

## Knowledge and government

### Technology

Research is empire-wide. Every city's science feeds one current technology; the queue accepts a distant goal and fills in its prerequisites.

- Use an original directed acyclic graph of about 80 technologies in eight eras: ancient, classical, medieval, renaissance, industrial, modern, atomic and information. A technology needs *all* of its prerequisites. Most later entries have at least two, so branches keep converging. Entering an era is an event with effects of its own.
- Cost comes from content, never from drawing position. It rises with the number of owned cities and falls as more known empires hold the technology.
- Keep progress when switching. Carry overflow into the next technology. At zero science show a stall and its reason, not a completion date.
- Other sources are research agreements, spies, trade with more advanced partners, conquest and great scientists.
- Every technology unlocks something a player can use. Reject content with missing references, cycles, orphaned unlocks or a technology that unlocks nothing.

**Ancient opening.** The [graph and catch-up references](PARITY.md#knowledge-belief-and-culture) favor converging paths and a discount for knowledge already encountered. For the first eight entries, replace the research queue with the requested goals, inserting missing prerequisites depth first in listed order, skipping discoveries and duplicates. Each additional city adds 10% of base cost; each known rival with the discovery subtracts 4% of base, up to seven. Only public knowledge counts. At base cost 12, two cities and one known holder pay 12.72.

Seeing another empire's unit or territory establishes contact. Each observer remembers contact even after losing sight. Meeting a city-state changes no price. Completed technologies of contacted empires are public from then on; their queues and partial payments never are. A fixed list of rival discoveries would miss both first contact and later completions. A cost-12 goal still costs 12 when an unseen rival knows it, then 11.52 on contact with that holder.

Spend the collected science and previous overflow in queue order, completing as many entries as paid for. Keep unused overflow even across an empty queue, but discard science earned while idle. An empty research queue is an unresolved decision whenever a city makes science and something is left to learn. Progress on removed goals stays with them. At five science per settlement, three payments finish a cost-12 goal and leave three toward the next. With no science and insufficient overflow, report a stall instead of a turn estimate. These starting costs target the [first era boundary](#pacing) with several cities contributing; the opening is not a campaign balance measurement.

### Policies and ideology

Culture buys policies at a rising cost. Policies are permanent.

- Three trees are open from the start, favoring a compact capital, broad expansion or conquest. Three more open at six policies or the medieval era: faith, city-states or the arts. Three open at twelve policies or the industrial era: commerce, empire or science. Finishing a tree gives a bonus.
- An empire adopts an ideology at the modern era, or earlier after 18 policies or three finished trees. Tenets come in three tiers, and higher tiers need a base of lower ones. Ideologies differ on how to win, not only on yields.
- Foreign tourism from a rival ideology turns public opinion. Discontent reduces happiness, and an empire in revolt may switch at the cost of tenets and a period of disorder.

### Religion

Faith first buys a pantheon belief, then a great prophet can found one of at most five religions, later enhance it and finally reform it. Beliefs are unique to one religion. Religions spread by passive pressure between nearby cities and along trade routes, and actively through missionaries, inquisitors and prophets. A city follows its majority. Founders gain from followers anywhere; follower beliefs help every city that follows, whoever owns it. An empire without a religion must have a worthwhile use for faith.

### Culture and tourism

Great works fill slots in buildings and wonders, with bonuses for themed sets. They can be traded. Archaeologists recover artifacts at sites created by real events earlier in that campaign. Works, wonders and later improvements produce tourism.

An empire's *influence* over another is its accumulated tourism toward them as a percentage of their lifetime culture. Levels at 10, 30, 60 and 100% grant growing benefits in trade, science and conquest. Open borders, trade routes and a shared religion speed tourism; differing ideologies slow it.

## Resources and trade

- **Resources.** Bonus resources improve a tile. Luxuries add happiness; duplicates are worth trading. Strategic resources are a stock that units and some buildings occupy while they exist. The same unit of a resource cannot be promised twice. An empire over its limit keeps its units, but those using the missing resource cannot heal or upgrade.
- **Shared pool.** Connected cities share resources; an isolated city uses only its own. This is the game's main departure from Vox Populi. [Resources](rules/resources.md) says what counts as supply and use, and [passage and isolation](rules/passage.md) when a city is cut off.
- **Trade routes.** A limited number of land and sea routes run for a set term. Foreign routes pay gold and exchange science and culture. Internal routes carry food or production. Routes are visible, can be plundered and expose both ends to religion and tourism.
- **Monopolies and corporations.** Controlling more than half the world's supply of a luxury grants a bonus; strategic resources have a lower first threshold. From the modern era, one corporation of each kind can be founded worldwide by an empire with a matching monopoly. It opens franchises abroad through trade routes and pays more as it spreads.
- **Treasury.** Units, buildings and roads cost [upkeep](rules/treasury.md#upkeep) every turn. When an empire cannot pay, [buildings close](rules/treasury.md#shortfall) in the displayed order, then one unit leaves each round until the empire is solvent. Closed buildings reopen by themselves. No debt and no state that prevents ending the turn.

## Foreign affairs

### Empires

- **Contact.** Meeting enables talks; embassies, open borders and further agreements follow with technology. Outside current sight, show dated knowledge, never live movements.
- **Relations.** Each rival holds an opinion made of named, decaying reasons: border friction, broken promises, competing wonders, shared enemies, ideology, past trades and conquest. Show the reasons a well-informed diplomat could know. A friendly rival can still refuse a deal that would hurt it.
- **Agreements.** Trade in gold, resources, great works, maps, open borders, passage rights, votes and cities. Declarations of friendship, denunciations, defensive pacts, research agreements and requests to join or stop a war. Revalidate the whole deal on acceptance; a stale offer expires with an explanation and no partial transfer.
- **War and peace.** War cancels trade, open borders and passage between the two sides. Conquest earns a warmonger reputation scaled by what was taken and why. Peace is negotiated from the state of the war and does not restore old agreements.
- **Vassals.** From the medieval era, a losing or threatened empire can become a vassal. The master takes a tax and directs wars and must protect it. A vassal can break free after a minimum term if its position recovers. Vassals still pursue their own victory.

### City-states

Sixteen city-states, each cultured, maritime, mercantile, militaristic or religious, with its own temperament. Influence comes from completing requests, diplomatic units, trade routes, protection pledges and clearing barbarians, not from handing over gold. It decays toward a resting point. Enough influence makes a friend; the highest above a threshold is the only ally, who receives resources, votes and military support. City-states can be bullied for tribute, conquered or liberated, each with lasting consequences.

A city-state is a seat with one city, which stands from the first round and [carries its name](research/civilizations.md#city-states). It works its land, builds and researches by the ordinary rules, but never trains a settler or takes a second city. Its [roads are open](rules/passage.md#links) to everyone at peace with it. Until deals arrive, the rival planner plays it. It starts without units: before combat exists, a warrior would do nothing except take ruins from the empires that look for them.

Banners, the log and the hex panel call it a city-state, never an empire.

### Espionage

Agents are few. Placed in a foreign city, an agent builds a network over several rounds, then spends it on missions: steal science or gold, sabotage production, incite unrest or cut a link. In a city-state, an agent sways influence. At home, one guards a city. As a diplomat in a rival capital, one gives insight and congress votes. Show duration, odds and the consequences of exposure before committing.

### World congress

The congress forms when one empire has met every other living empire and any empire has reached the renaissance. It meets every 25 rounds, then every 15 from the atomic era. The host and two others each propose a measure from about 18 kinds, including embargoes, world projects, resource bans, army taxes, a world religion and a world ideology. Contributors to world projects earn tiered rewards.

Votes come from membership, hosting, allied city-states, wonders, policies, religion and diplomats. A tie fails. Announce the effect, duration and voters for every measure. Expiry removes only that measure's effects.

## War

- **Stacking.** One combat unit and one civilian per hex. Ships and embarked units follow the same limit; aircraft sit in cities and carriers.
- **Movement.** Terrain costs, rivers, roads, zones of control, embarkation and lines of sight. Preview reachable hexes, known threats and expected losses. A surprise obstruction stops movement at the last legal hex, charges only for movement made and reveals nothing beyond sight.
- **Roles.** Recon, melee, ranged, skirmisher, mounted, siege, armor, naval melee, naval ranged, submarine, carrier, fighter, bomber, missile and nuclear, each with a counter. Units earn experience, choose promotions and upgrade for gold inside friendly borders.
- **Supply.** Cities and population support a number of units. Each one over the limit slows growth and production everywhere. War weariness lowers the limit in long wars.
- **Barbarians.** Camps appear in unseen land, raid improvements, steal gold and capture civilians. Clearing one pays gold and pleases nearby city-states.

### Exploration

The first land units use these rules. A scout has 4 movement and sees two hexes away. A warrior, settler or worker has 3 movement and sees one hex away. Settlement restores the allowance unless a [worker is busy](#first-expansion). Warriors and scouts take the combat slot; settlers and workers take the civilian slot. Only units of the same owner can share a hex. A city does not take a slot.

- Entering a plain costs 1, a hill or woodland 2. Crossing a river adds 1 in either direction. Mountains and coast bar these units. Even a settler can therefore cross a river into rough land in one fresh turn. A step along a [road](rules/passage.md#laying-roads) costs half a move unless it crosses a river. Pay the full cost or stay put.
- Adjacent hexes are always visible. A scout sees a second-ring hex if at least one common neighbor is neither woodland nor mountain. A city sees its whole three-hex work area: its governor can already report those yields. Combine all friendly sight. Keep terrain, yields, improvements, the last known foreign owner, any foreign city center and the round last seen when sight is lost, but remove foreign units. This includes land glimpsed partway through a move. Learn and remember a river when both banks are in sight.
- Report foreign ownership on visible tiles. At a settler's location show whether city spacing bars founding, even when the nearby center is outside sight. This is a site fact, not a location report: trying to found cannot be used to learn more. All land a city can claim is already within its sight.
- A move names successive adjacent hexes, excluding the start. Preview its cost and the cheapest cost to each reachable hex from the actor's observation alone. Assume plain land, no crossing, no road and no unit where the respective fact is unknown. Mark routes through fog as uncertain; prefer a fully visible route on a tie. Visible foreign units block movement, as does a friendly unit in the same slot.
- The first unit to enter [ruins](rules/finds.md#ruins) takes what they hold, even in the middle of a move. Neither the map nor a preview says what that is.
- Refuse a known illegal path as a whole. On acceptance, update sight after **each** paid step, including intermediate stops. Continue until the next step is blocked or unaffordable, without rerouting. Keep unused movement and report the first unentered hex, not anything farther along the path.

**Example.** A scout at column 0 follows a straight row of plains toward column 4. A warrior at 3 is out of sight. The preview costs 4 whether or not the warrior is there. With the warrior, the scout stops at 2 with 2 movement left. The warrior is now visible; trying to enter 3 again is refused for no cost. Hex 5 remains unknown. This lets a player issue a useful order beyond sight without probing the fog by trying orders.

### Damage

Units have 100 health. Apply all strength modifiers first, then compare strengths. The stronger side deals the damage below, interpolating between rows and rounding down. The weaker side deals 900 divided by that figure, rounded down. Melee attacks damage both sides; ranged attacks damage only the target. A seeded roll then changes each figure by up to 15%; the preview shows the range.

| Strength ratio | Stronger deals | Weaker deals |
| --- | ---: | ---: |
| 1.00 | 30 | 30 |
| 1.25 | 40 | 22 |
| 1.50 | 52 | 17 |
| 2.00 | 75 | 12 |
| 3.00 or more | 100 | 9 |

Units heal if they did not move or fight: 5 health in enemy land, 10 in neutral, 15 in friendly and 20 in a city.

### Cities under attack

Cities have health, strength and a ranged strike that grow with population, buildings, garrison and terrain. Blockading every adjacent approach stops healing and isolates the city. Only a melee unit can capture. The conqueror chooses to annex, keep as a puppet, raze over several rounds or liberate to a former owner. Puppets run themselves at reduced output but do not raise technology or policy costs. An original capital can never be razed. If an empire loses its capital, its largest remaining city takes over, breaking ties by stable city ID.

## Computer rivals

One local planner plays each rival from its own observation and dated memory. People and rivals share the same rules, costs, visibility and victory tests. Leaders have different priorities, not secret map access. No cloud inference or GPU.

| Layer | Decides | Reconsiders when |
| --- | --- | --- |
| Grand strategy | Which victory to pursue and whom to stop | A path closes, a rival nears victory or ten rounds pass |
| Economy | Research, policies, city roles, production, workers, settling | Shortages, a siege or a new strategy |
| Diplomacy | Opinions, deals, wars, city-states, congress votes, spies | Offers, betrayals or changed power |
| Operations | Objectives, muster, reinforcement and withdrawal | Losses, or half an army's strength gone |
| Tactics | Unit moves, focus fire, screening, siege and retreat | Every turn |

- Prefer continuity over swinging between close options. Reserve gold, units and resources before committing them. Give up failed campaigns.
- Value content by applying its [effects](adr/0002-content-effects.md) to the rival's own situation, so new content needs no hand-written preference.
- React to a threat from another rival as to one from the human. Try to block a visible win: compete for allies, sabotage, vote against it or go to war.
- A developer trace names the observation, goal, alternatives, deciding factors, chosen orders and work used. It never changes a result or reaches another player.
- Eight difficulty levels. The fourth uses equal rules. Lower levels help the human and higher ones help rivals, with exact amounts, triggers and recipients shown at setup and in the ledger. Bonuses never adapt secretly.

### Opening economy

The first planner scouts, settles, improves, builds, spends gold and researches. It gives one order at a time and looks again before the next, because a move can reveal something. All of this is a starting point to tune, not a balance claim.

- **Value.** One unit of food, production or science counts 3, culture 2 and gold 1, over a horizon of 40 rounds. Gold counts 3 as well while the rival [runs short of it](rules/treasury.md#computer-rivals). To value a building, technology or improvement, apply its effects to each city as it would be with one more citizen, and compare. The planner never looks at an entry's name.
- **Research.** Choose the goal whose whole path returns the most for its remaining cost. Count what each technology unlocks, less what the new buildings cost to make. A new improvement is worth only what it adds over the best one already possible on the same hex, or unlocked earlier on the path.
- **Production.** Choose the best return per production spent. A lost citizen is part of a settler's price. A process competes on the same terms and is reconsidered every turn; other work is finished once started, unless a settler has nowhere left to go.
- **Settling.** Score a site by its yields at two and at five citizens, less the food they eat, and discount the walk. Count deposits with the yields they will add, and [what the city does to happiness](rules/happiness.md#computer-rivals), new luxuries included. Keep the chosen site until it stops being possible. Have one settler on the way, plus one for every four cities. Avoid land near a border that could hide a city center. When a site turns out to be barred, trust its neighbors less. A settler with no good site checks the doubtful ones, then explores.
- **Workers and scouts.** A worker takes the job with the best gain for the time it needs. When judging whether to train another worker, count each hex once, however many improvements would suit it. Roads compete with the other jobs. Scouts reveal unknown land and visit ruins first, then return to land unseen for 20 rounds; warriors do the same within six hexes of a city. Units standing in the way of another move aside, a whole line of them if need be, so civilians cannot block each other in a pass. Only a settler makes a settler move, because two that could each push the other never get anywhere. A settler that can go nowhere this turn makes way for anyone, or it could shut a worker in for good.
- **Roads.** For each city that is cut off, find the way to the capital that needs the least work, over land the rival knows and may use. Gain is what every city it joins would earn, less the road's upkeep, plus [the worth of the citizens it contents](rules/happiness.md#computer-rivals), judged at the size the city will grow to, because a new city soon has unhappy ones. The time is that of all the hexes still missing, so a road gets more urgent as it nears completion. Any worker may take the nearest hex. A worker that finishes a job chooses the next one afresh. On connection gold alone, farms always won and most cities stayed cut off.
- **Gold.** Keep a reserve, take upkeep off every gain, and start nothing the treasury could not bear. Spend the rest on whichever of land, an investment or a civilian returns the most. [The treasury](rules/treasury.md#computer-rivals) has the amounts.
- **Memory.** Besides its map, the rival remembers its errands, the barred sites it has stood on and, for ten rounds, where it met units of others. It plans its journeys around those. Without that, a settler turns back to a pass as soon as the unit holding it is out of sight, and [walks to and fro forever](evidence/rp-026.md#three-stalls). Nothing else carries over between turns.
- **Stopping.** A refused order ends the turn. That would be a planner defect, but it must not hang the game.

**Example.** In [the rival opening](../scenarios/rival.json) two tiles are much richer than the rest, and only column 12, row 3 touches both. The rival walks its first settler two hexes to found there. If an unseen army, treasury or landscape changes, every one of its orders stays the same until something new comes into view.

## Pacing

Tune costs so that the leading empire enters each era near these rounds in a contested game on equal rules.

| Classical | Medieval | Renaissance | Industrial | Modern | Atomic | Information | Round limit |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 55 | 105 | 155 | 205 | 250 | 295 | 335 | 500 |

These are our targets, not measurements of Vox Populi; [the evidence on its pacing is thin](research/strategy-games.md#pacing-evidence). Early wins stay possible. If they dominate, tune effort and counterplay rather than adding an era lock.

## Endings

Check after every accepted order, each settlement and the world step. The first empire to meet a condition wins at once. Show live progress for every known empire, computed by the same rules that award victory.

| Path | Condition | Counterplay |
| --- | --- | --- |
| Domination | You or your vassals hold every original capital, or no other empire survives. | Defend or liberate a capital; build a coalition. |
| Science | Complete a launch program, then build six ship components, deliver them to the capital and launch. Losing the capital loses delivered components. | Out-research, sabotage or take the capital. |
| Culture | Reach 100% influence over every other living empire, with an ideology, contented public opinion and a completed world-culture project. | Raise lifetime culture, change ideology, embargo or attack. |
| Diplomatic | Win a world-leader vote with at least the required votes. | Win over allied city-states, or vote for someone else. |
| Score | Lead at the end of round 500, by the published score formula. | Any |

If several empires qualify in the same world step, the higher score wins; an exact tie is shared. Losing your last city ends the game with a defeat report. After a result, show the decisive change, standings and campaign history, and reject further orders.

### Winning the diplomatic vote

World-leader votes start in the atomic era, at every second session. Each empire backs one candidate. The highest total wins if it reaches the requirement:

`living empires + 1.5 × living city-states, rounded up + city-states captured or destroyed`

A full world of eight empires and 16 city-states needs 32. An empire has two votes for membership, one for hosting and two per allied city-state. Extra votes come from wonders, policies, religion and diplomats, up to about 16.

| Allied city-states | Extra votes | Total | Result |
| ---: | ---: | ---: | --- |
| 14 | 1 | 32 | Wins without any rival's vote |
| 10 | 9 | 32 | Wins without any rival's vote |
| 8 | 8 | 27 | Needs help or another ally |

If eight city-states have been conquered, the requirement is 28 but allies and hosting supply at most 19, so conquest cannot shortcut this path. The leading candidate gains three permanent votes after a failed vote.

## Interface

A native 2D atlas, not a 3D flyover. It must stay readable with this much information on screen.

- **Map.** Pan, zoom, and select by pointer or keyboard. Overlays for yields, resources, borders, religion, tourism, trade, threats and connections. Show ownership and state by symbol or pattern as well as color. Tint territory lightly inside its border.
- **Camera.** Keep the map filling the view. Scroll at most two hexes past its edge, onto a framed margin, and open closer on a map too small to fill the view. Centering on a hex shows the margin only where the whole map is smaller than the view.
- **Zoom.** From further away show less, not the same things smaller. Text that would drop below 13 points or touch its neighbor gives way to a simpler mark or disappears. Yields first lose their figures and keep their symbols. Then the marks of resources and finds go, and the land is drawn with fewer and simpler pictures. A yield that a banner or unit would cover is left out.
- **Production choices.** Each choice is one button with its name, its time and the [change to this city](rules/settlement.md#production) as signed figures with their symbols. Nothing needs hovering; the cost and the general rule stay there. If the figures do not fit beside the name they go below it. A building that would change nothing yet says so.
- **Gold.** The top bar shows the treasury and what a turn adds to it after upkeep. It opens into each city's share, the upkeep of units and roads, and the order in which buildings would close. If the next settlement will close a building or cost a unit, the figure takes the warning color and a line above the turn button says which. The price of a unit stands beside the choice to train it, and that of an [investment](rules/treasury.md#what-gold-buys) beside the first building in the queue.
- **Happiness.** The top bar shows the score with a face that smiles from 50 up and frowns below. It opens into happy and unhappy citizens, what a low score costs, every city's share and what each citizen expects. A city lists what pleases its citizens and each cause of unhappiness with its shortage and [remedies](rules/happiness.md#causes-and-remedies). Each change of penalty is an alert and an entry in the log. The score also opens into the [golden age meter](rules/golden-ages.md#what-the-player-sees), and a city says which luxury it asks for or celebrates.
- **Banners.** The player's cities show name, citizens, progress to growth, current production and turns left. A dash means the city is not growing, and an exclamation mark that it is losing food. A city without work says so in the warning color. As the map shrinks, the current work goes first, before it would touch a unit or a yield below, then growth; name and citizens stay. Where even names would touch, a name goes before the citizens, and a foreign city keeps only its symbol. A foreign city shows only what the player has observed, which so far is its name and, below it while there is room, its owner or that it is a city-state.
- **Roads and connections.** Roads are always drawn as pale lines with dark edges that bend through the land, dashed where damaged and washed out where only remembered. The connections overlay follows the same lines. It draws every [link the player knows](rules/passage.md#what-an-empire-knows) by what it means to them: thick while one of their routes uses it, thin while merely open, dashed with a gate while closed to them, dashed with a cross while damaged. A link the player is not informed about is dotted unless a route uses it. The gate or cross is filled in where it keeps a city from its capital. Meanwhile city banners show the connection instead of growth and work, and the empire panel lists every city's.
- **One change to a road.** With the overlay on, pointing at a road names its owner, whether it is open to the player and until when, which of their cities use it, and what one change would do to them: opening it if it is closed, repairing it if it is damaged, closing it if it is another empire's, damaging it otherwise. A city-state's road is open to everyone, so it forecasts damage. The outcome is the ordinary [preview](rules/passage.md#finding-a-route), so it never speaks of another empire's cities.
- **Minimap.** The whole world in a bottom corner of the map: known land in its map colors, own land filled in dark, foreign land with a dashed outline, and a frame around the part in view. Unexplored land stays blank, one even tone whatever lies there. Pressing or dragging on it puts the map cursor on that hex and centers the view there, and Ctrl with an arrow does the same ten hexes further on, or at the edge. The selection stays, so a unit can be sent to a place found this way. Like the alerts, it moves to the other side when it would cover the map cursor, but not from under the pointer that has just put the cursor there. It can be hidden.
- **City sites.** With a settler selected, mark the best places for a city and [weigh the one pointed at](#weighing-a-city-site): what founding there gives, what speaks for and against it, and what is still unknown.
- **Screens.** City, technology tree, policies, religion, culture and great works, diplomacy and deals, city-states, trade routes, espionage, congress, military, resources, happiness, victory progress and event log. One screen lists every city and changes its production in place.
- **Flow.** One button leads to the next unresolved decision, then ends the turn. After an order that leaves a unit nothing to do, the game [moves on](#moving-on) to the next decision by itself. Alerts jump to their cause, and their box moves to the other side when it would cover the map cursor. Report a first meeting even if the other empire is already out of sight. Never require dismissing one dialog per event. Every alert stays in the event log by round, and the log is saved with the game.
- **Explanations.** Every number opens its ledger. Every refused action says why. Selecting an isolated city answers what stopped, what still works, who can reopen the route and what could bypass it. The way round is the one that needs the least work over land the player knows and may use, the same search a rival plans its roads with; if part of it is out of sight, it says it may not work. If several roads are blocked, it names each and says that all are needed. A city that is [cut off](GLOSSARY.md#connected-and-isolated) says all this at once. One that was never linked says so in one line, and the rest with the overlay on, because early in a game that is every new city.
- **Handbook.** A searchable in-game reference with an entry for every unit, building, technology, policy and concept. Its rules text is generated from the content data, so it cannot disagree with the game. First-time hints can be switched off.
- **Skip.** Skipping quiets a unit for this turn. It only changes which decisions the button visits, so it is not an order and never reaches a save. Sleeping is a [standing order](#standing-orders).
- **Motion.** Units travel along their path. Founding, growth, new land, finished work, discoveries, first meetings and a new turn each get a brief, quiet mark where they happened, and a discovery names what it unlocked. Motion never delays input and never shows anything out of sight. It can be shortened or turned off, and nothing is conveyed by motion alone.
- **Event log.** Open the log with L. The newest round comes first. An entry leads back to the place observed, even if the unit has since moved or gone. Discoveries and the start of a turn belong at the capital, or the first unit before founding. A meeting belongs where the other empire first came into sight, never where it went afterwards. If a unit introduced it, name the kind of unit even with motion off. Buying land counts as well as claiming it by culture. What ruins held and the first sight of a natural wonder each make an entry. A city makes an entry when it is cut off, naming the empire that closed the road it used if one did, and when it is connected, even if both happen before the player's next turn. A city that was never connected makes none until it is. Settings, file errors and other messages about this computer stay out of campaign history.
- **Settings.** Kept on this computer, outside saves, so they never change a campaign. A file that cannot be read gives way to the usual settings, with an alert, and stays as it is until the player changes a setting.
- **Sound.** Short cues for turn start, combat, discoveries and warnings, plus quiet background music, with separate volume controls. Nothing is conveyed by sound alone.

**Input.** Pointer and keyboard reach the same actions. The in-game guide lists both on its first page, and on its second shows every kind of land, improvement, resource and mark on the map. A map cursor moves with the arrow keys; Space selects at it and M moves the selected unit there. Selecting repeatedly on one hex cycles through units that can act, then the city, then spent units. With a city open, the first press on nearby land only points at it, so it can be worked or bought. While a turn, save or load is running, refuse anything that would change the world and say why, but keep panning, zooming and selecting. Input that follows an ordinary order waits for its result and then acts in the order it was given, on the item the player was shown. If the order is refused or cut short, or a save fails, drop what was waiting and say so. End each frame at its first key press or click, so that nothing arriving later changes what the press meant. A reply never pulls the cursor back if the player has moved on.

**Atlas style.** An old printed atlas: ink drawings over pale washes of color, and Charter for all text. The owner [chose it](evidence/rp-049.md#the-owners-choice) from three samples. [The land](#drawing-the-land) has its own rules. Ownership and state use shape as well as color: own borders are solid and own units round, foreign borders are dashed and foreign units diamonds. Own land has a blue tint. Foreign land has a plum one, with small diamonds where its hexes meet, because color alone would not carry. A filled token can still act. A citizen the player placed is a yellow square, and the governor's are round. A route or reachable hex that depends on land out of sight is dotted and worded as a maybe. Remembered land is pale, and so are its drawings. Unexplored land is brown paper crossed by compass lines, darker than any land, and a line marks where knowledge ends. Keep each hex in rows so that nothing covers a label: yields at the top, units or citizens in the middle, the ringed mark of a resource or find at the foot, and a city's banner at the foot of its hex. The line below it, with the current work or the owner, may cover the land of the two hexes below, never a unit or a yield. Units directly beside a city stand higher so that its banner does not touch them. Text is at least 13 points with a contrast of 4.5 to 1. New symbols join the same line-and-fill set and the [asset ledger](ASSETS.md).

### Drawing the land

The land joins up, like a drawn map. The panel names a hex, but the map alone should tell the kinds apart, in grayscale and at every zoom.

- **Land.** Each climate has its own wash of color, ground cover, trees and shape of hill. Colors blend into the next hex of land, and woods and hills reach across the edge. Marsh, floodplain and oasis have drawings of their own.
- **Edges.** Coasts, rivers and the limit of what is known wander along the sides of hexes, and both neighbors share one line. Coasts have water lines on the sea side. A faint grid keeps every hex countable.
- **Improvements** are part of the land: fields, plantations and pastures lie flat under the roads; mines, quarries, camps and wells stand beside them. One that exists only in the content data gets a workshop.
- **Cities** grow with their population. From 4 citizens they have a hall, from 7 a wall, and from 10 a larger hall. A foreign city always has the same size, because its population is not known.
- **Resources and finds** each have their own mark in a ring at the foot of the hex. The ring turns dark once the resource is improved. A resource without a drawing gets the mark of its kind.
- **Under figures** the drawings fade: with yields shown or a city open, the pictures turn pale and each yield has a backing.

Draw only from the player's own observation. Vary a drawing by its position, never by the game's random numbers, so that a hex looks the same each time and drawing cannot change a campaign. Final art waits for M8.

### Moving on

Decisions come in a fixed order: research, cities, then units by number. The next one is the first after what the player is looking at, starting over at the end, so a decision passed over comes back last.

After an order that leaves a unit nothing to do, the game goes where the button would lead. A setting turns this off. A move, a long walk, exploring, sleep, skipping and starting an improvement all count.

- **Quick presses.** Wait 0.3 seconds after the order first. A hurried second press, such as a double right-click, then still goes to the unit that was shown and not to the next one.
- **Looking around.** Any press, drag or scroll during that wait keeps the player where they are. Without a fresh order the view never moves.
- **Staying.** Stay with a unit that can still act, whose move was cut short, or whose order was only canceled. The first two need a decision or a look at the reason.
- **Cities and research** never move on. Players often add a second item there.
- **Opening a turn** keeps the view where the player left it. Going straight to a decision could replace the map with research or take the player away from the changes they were watching. Enter goes on when they are ready.

**Example.** The player passes over the settler, puts the warrior to sleep and does nothing else. The scout is selected 0.3 seconds later, and the settler after the scout has its orders.

### Standing orders

A standing order saves the player from repeating a decision already made. It is not a new power. Each step is an ordinary order, recorded, replayed and refused like any other, and it is chosen from the player's own observation alone.

- **Go to.** Sending a unit beyond this turn's reach uses this turn's movement and remembers the destination. Find the route again each turn from what is known by then.
- **Explore.** A scout or warrior chooses where to look by the rule [computer rivals](#opening-economy) use, until nothing in reach is left to see. A warrior looks only near the player's cities, so it needs one first.
- **Improve.** A worker takes jobs by the rivals' rule for workers.
- **Sleep.** The unit stays quiet until woken.

Standing orders continue in unit order as the player's turn opens, after settlement and before the autosave. What they uncover is then on the map before the first decision, and a unit that was stopped can still use its remaining movement. A unit with a standing order is not a waiting decision, even with movement to spare. A worker sent away in the middle of a job finishes it first.

Arriving ends the order. So does a blocked step or the loss of every known way: the unit then asks for orders and an alert says why. An accepted order given by hand replaces it, and it can be canceled at any time. The session keeps standing orders in the save, as it does the rivals' memories, because forgetting them would mean giving them all again.

- **A blocked step** is one where another unit stands. Land that turns out slower or impassable is not a reason to ask: the unit looks for another way at once. Asking each time would interrupt [three walks in four](evidence/rp-039.md#why-land-does-not-stop-a-walk) on unexplored land.
- **Units in line** wait for each other: one behind another tries again after the rest have moved. If the unit in front stays where it is, the one behind stops and asks. It does not ask in the turn the order is given, because the player may be about to move the one in front.
- **Going round a rival.** Each time a walking unit chooses its way, it notes the rivals' units in sight, and it avoids those hexes until the player sees them empty. Otherwise it would turn back as soon as the rival was out of sight, and walk to and fro. A new order starts without these notes.
- **Exploring past other units.** An exploring unit has no destination to lose, so a rival's unit in the way does not make it ask. It looks elsewhere and keeps the same notes. Without them [a guarded pass](evidence/rp-041.md#why-a-scout-remembers-rivals) draws it back again and again, and much of the map stays unseen. One of the player's own units that stays in the way does make it ask. A rival's planner would move that unit aside, but a standing order never moves a unit the player did not send.

**Example.** On a single row of plains, a warrior at column 0 is sent to column 8. One order takes it to 3, 6 and 8 on successive turns. If a rival's unit is standing in sight at 7 when the third turn opens, there is no way round. The warrior stays at 6 with all 3 movement, and asks.

### Weighing a city site

With a settler selected, the map marks the sites worth walking to. The panel weighs whichever hex the player points at, marked or not. Both use only what the player knows.

- **Marks.** Rank sites by the rule [computer rivals](#opening-economy) use, from where this settler stands, without those that a known city or empire bars. Mark the best one, then the best at least four hexes from every mark so far, and so on, so that each mark could become a city of its own. Leave out land within three hexes of where another of the player's settlers is being sent.
- **What founding gives.** Show the yields of the first turn, with food after the citizen eats. Work them out by the rules that would found the city, including the land it would take, a road already there and a deposit under its center. Below them show the same for five citizens, on the best of the land the city could ever claim, as that land is today.
- **For.** Deposits and natural wonders in that land. Call a luxury new if no city of the player has one. Say so if existing road would connect the city at once.
- **Against.** How far the nearest known city is, how many hexes in reach already belong to a city, and how many more another known city could also claim. The road it would need to the capital and the time for one worker, whose passage that road depends on, or why there can be none.
- **Unknown.** Hexes in reach never seen or out of sight, foreign land close enough to hide a city that would bar this one, and a way for a road that is partly out of sight. Land never seen adds nothing to the figures.
- **No city.** Where none can stand, name the known city that is too close, or the empire that owns the land.

Only the hex a settler stands on tells whether an unseen city [bars founding](#exploration), on the button that founds. The marks and the reasons for every other hex ignore that answer, even where it has just been given. Otherwise a settler could be walked about to find a hidden city.

**Example.** Memphis stands at column 2, row 3 of a plain. Iron, silver and wheat lie around column 8, and a rival's city stands at column 14.

- Column 6 shows +3 food, +2 production and +1 gold at first, then −2 food, +5 production and +1 gold with five citizens. For it speak iron, wheat and silver, a new luxury. Against it: Memphis is 4 hexes away, so of 36 hexes in reach 1 is taken and 8 are shared, and joining Memphis takes 3 more hexes of road, about 9 turns for one worker. Ten hexes in reach are unexplored.
- Column 11 adds a doubt. The player has seen the rival's land but not its city, so a city that would bar this one may be near.
- Column 4 has no figures: Memphis is 2 hexes away.

## Saves

Save locally at human decision boundaries, including after any order. Autosave at the start of each human turn. A game claims its own autosave file when its first turn ends, and a loaded game claims a new one the same way, so neither playing on from an old save nor a second open window overwrites another game's autosave. There are ten files. When all are taken the oldest makes room, but never the one just loaded, even if a new game follows, or one that an open window is using. Player saves cannot use the names of autosaves or the quick save. Keep the previous good save when a write is interrupted. A save counts once its file is in place: if only the folder sync after that fails, report success, because the new file is whole and a power cut could at worst bring back the previous one. Block every change to the world during save, load and rival turns. A failed or incompatible load names the problem, leaves current play intact and never regenerates a world. A resumed campaign must produce the same events, rival decisions and result for the same remaining orders, so a save includes each rival's memory and the player's [standing orders](#standing-orders). A replay follows the recorded rival orders and does not ask the planner again. It does carry out the player's standing orders again, and each step must match the recorded one. A finished game reopens on its report.

**Opening check.** Save [the expansion](../scenarios/expand.json) as round 30 opens. Loading returns to that decision without paying again. Continuing with the same script must match every event through round 60. A replay instead starts with the recorded setup and follows the recorded orders, including refusals but not queries. Compare at each order, including the world step on the last handoff. Report the first difference by order number (from 1), round, actor, action and field. Changing a goal counts even if it would give the same research queue. After the last order, both the saved position and the player's event log must be the ones the orders lead to. Loading restores the log without playing old movements or marks again.

## Hardware and performance

Targets to demonstrate, **not measured results**. An [early synthetic world](evidence/rp-018.md) came in under them without war, trade or diplomacy. The owner's laptop is the reference machine.

| Part | Reference |
| --- | --- |
| Model | Framework Laptop 13, AMD Ryzen 7040 series |
| Processor | Ryzen 7 7840U, 8 cores and 16 threads |
| Graphics | Integrated Radeon 780M, Mesa 26.3 |
| Memory | 16 GB, shared with graphics |
| Display | 2256 × 1504 at 60 Hz, scale 2, which leaves **1128 × 752 points** for layout |
| System | NixOS, Wayland under Hyprland |

Measure a release build offline, full screen at native resolution, on AC power with the balanced power profile. Record the power state, kernel, Mesa version, build, scenario and seed. Report a battery run as well, without gating on it. No other machine or software renderer can certify the targets, and passing here promises nothing about weaker laptops.

Every screen must fit 1128 × 752 points. Also check the layout at 1920 × 1080 with scale 1, and offer an interface scale setting.

- Collect at least 20 late-game waits from saved positions after round 250 with all eight empires active, 16 city-states, populated trade routes and contested fronts. Time from End Turn to usable human input, including every actor, autosave and mandatory presentation. Exclude optional animation. Nearest-rank p95 under 5 seconds. Report median, p95, slowest and per-system costs.
- While panning a dense region with an overlay, p95 frame time at most 33 ms over 10 seconds. Peak resident memory below 2 GiB in the same campaign. The command-line simulation needs no display, graphics device or network.

## Acceptance

| Check | Required observation |
| --- | --- |
| A1 · Connections | [Every passage case](rules/passage.md#fixture-closed-pass) agrees in the lab and on the map. Previews and refused orders never advance time or leak hidden information. |
| A2 · Durable history | Resume before a closure, a congress vote and a victory. The same remaining inputs give the same events, rival choices and ending. A damaged save and an interrupted write preserve the last good game. |
| A3 · Whole campaign | Start any civilization on a valid world and reach the information era by legal play, without debug grants. Geography changes a sensible research, policy and settling choice. |
| A4 · Fair opposition | Two worlds with identical observations and memory but different concealed armies produce identical rival decisions. Rivals can complete each victory path and act against a visible impending win. |
| A5 · Interacting systems | Trace one religion, trade route, corporation, spy mission, policy, wonder and congress measure from source to effect to expiry. Every ledger adds up, and nothing pays twice. |
| A6 · Finality | Exercise each path, an early win, last-city defeat, simultaneous qualifiers, a failed world-leader vote, an exact score tie and the round limit. Stop at the decisive moment. |
| A7 · Player readiness | Play from setup to results through the Linux interface, including save and resume, with every system reachable. Meet the hardware targets with reproducible evidence. |
| A8 · Parity | Every system marked match or adapt in [parity](PARITY.md) works in the full campaign for people and rivals, and the content targets are met. |
| A9 · Worth playing | The owner has played each milestone build and answered [the questions below](#owner-builds). Their findings are resolved or explicitly deferred by them. |

### Owner builds

The owner judges every build by these questions, besides the milestone's own. Bring the measurement along, but it never replaces the answer.

| Question | Measure |
| --- | --- |
| Did you have to repeat a decision you had already made? | Presses per round in a scripted game; how often an unchanged city asks for attention |
| Could you tell how your empire was doing at a glance? | None |
| Did production and research choices say what they would do for you? | Every figure shown matches the ledger afterwards |
| Was another city still a pleasure to run? | Decisions per city and round, by number of cities |
| Could you read the map at every zoom? | Smallest text; labels that touch |
| Did exploring turn up something that changed a plan? | How often a find changes the best known city site |
| Were you looking forward to something next turn? | None |
| Did you want to play one more turn? | None |

## Open questions

Nothing here blocks the first task.

- **Agents:** source the abilities and uniques of the eight civilizations; design the technology graph; settle costs against the pacing targets.
- **Evidence needed from play:** how often games end before the industrial era, how much late-game management remains, and whether closing a pass offers several credible responses.

Outside this release: other platforms, other map sizes and game speeds, a public mod kit, scenario and advanced starts, random events and 3D presentation. Multiplayer is outside the project.
