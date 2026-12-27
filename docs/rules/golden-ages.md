# Golden ages and celebrations

Two rewards for contented citizens. An empire with more happy citizens than unhappy ones fills a meter towards a **golden age**, which raises yields everywhere. A single city **celebrates** when a luxury it asked for reaches it, and grows faster for a while. In Vox Populi, too, [surplus happiness fills the meter](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvPlayer.cpp#L25213) and a city [asks for a luxury](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvCity.cpp#L10307) its owner has seen. Ours differs where the [network](passage.md) comes in: a luxury has to reach the city, and each one is a novelty only once. All amounts here are [content](../adr/0002-content-effects.md#first-content-file) and starting values.

## Golden ages

- **The meter.** Each settlement adds one point for every happy citizen beyond the unhappy ones, over the whole empire. Below [balance](happiness.md#what-the-score-changes) it adds nothing and takes nothing away. It keeps filling during an age.
- **Cost.** The first age costs 200 points and each further one 150 more than the last. Every city after the first adds 5% to all of that, so founding one moves the goal at once.
- **An age begins** at the end of the settlement that fills the meter, and what is left over counts towards the next. It raises the next ten settlements: 20% more production, gold and culture in every city. The tenth pays in full.
- **A second age that begins early** follows on from the first. Neither loses a turn: with four turns of the first left, fourteen turns remain.
- One settlement begins one age at most.

The higher yields also help to [meet needs](happiness.md#unhappy-citizens) while they last, and count in the census like any others. When an age ends, some citizens may be unhappy again.

**Example.** An empire of three cities has 21 happy and 9 unhappy citizens. Its first age costs 200 × 110% = 220 points, and it gains 12 each turn. With 212 in the meter, the settlement that opens round 60 brings it to 224: the age begins with 4 points towards the next, which costs 350 × 110% = 385. Rounds 61 to 70 open with the higher yields. The forecast during round 60 shows them already, and during round 70 no longer, because a forecast is always about the next settlement.

## Celebrations

- **Asking.** A city with at least five citizens asks for one kind of luxury. It has to be one that has never reached the city, that has no known deposit within three hexes of it, whoever holds that land, and that its empire has seen on land no other empire is known to hold. It takes the kind with the nearest deposit, but one that no other city of the empire is asking for if there is any.
- **Arriving.** At the end of a settlement in which the city could use the luxury, through the [shared pool](resources.md#who-can-use-it) or from its own land, it stops asking and celebrates. Its next ten settlements add 25% to a food surplus.
- **Isolation.** A city that is cut off receives nothing from the pool, so it goes on asking. What the empire already has is then a reason to build the road.
- **Once each.** Every luxury that reaches a city is known there from then on, asked for or not. Closing and reopening a pass therefore never makes anything new again. A celebration that has begun lasts its ten turns even if the road closes.
- **Asking again.** When a celebration ends, the city asks for something else in the same settlement. After 30 rounds in vain it changes its mind if there is another kind to ask for. A city that has shrunk below five citizens by then stops asking.

A celebration speeds growth and [unhappiness](happiness.md#what-the-score-changes) slows it. Both are percentages of the same surplus, so they are added before they are applied: 25% faster and 30% slower make 5% slower. A shortage of food stays as it is.

[City-states](../SPEC.md#city-states) have no happiness, no meter and no wishes.

**Example.** B asks for silver, which only the capital has. The pass between them opens, and at the next settlement B can use the silver. It celebrates: a surplus of 8 food becomes 10 for the ten settlements after that. The pass closes and opens again meanwhile. That changes nothing about the ten turns and starts no others, and B never asks for silver again.

## What the player sees

The happiness score in the top bar opens into the meter: points, cost, what a turn adds and how long that will take. During an age a sun in the top bar counts the turns left. A city says what it asks for, until when, and what that would bring. If its empire has the luxury already, it says which city does and that connecting them would bring it. The panel of a hex with a luxury names the cities that ask for it. The food ledger shows what a celebration adds, and the forecast for a road or a pass says which city it would let celebrate. The beginning and end of an age, new wishes and celebrations are entries in the log.

## Computer rivals

- **The meter.** A happy citizen beyond balance is worth a share of the next age as well: what ten turns of it would yield, divided by its cost.
- **Wishes.** Improving a luxury, buying its hex, settling beside it or building the road that brings it counts for what the celebrations of the cities asking for it would grow.
- **Nothing lasting on borrowed yields.** A rival judges buildings, upkeep and roads by what its cities make without the age. Otherwise it would take on upkeep in ten good turns that it cannot pay afterwards. The [marks for the player's settlers](../SPEC.md#weighing-a-city-site) follow the same rule.
