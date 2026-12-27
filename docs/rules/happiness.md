# Happiness

Citizens compare their city with the rest of the world and grow unhappy where it falls behind. In Vox Populi, too, one empire-wide score [weighs happy citizens against unhappy ones](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvPlayer.cpp#L20873-L20902), and needs are measured against a world median. Ours takes that median openly, every few rounds, and says for each unhappy citizen what is wrong and what would help. The [table of scores](../SPEC.md#happiness) is in the spec. All amounts here are [content](../adr/0002-content-effects.md#first-content-file) and starting values.

## The census

- **When.** As every fifth round opens, before anyone's turn. The result holds until the next one. Before the first, in round 5, citizens expect nothing.
- **What.** It takes every city of the eight empires with at least three citizens and divides what the city makes by its citizens: food and production together, gold, science and culture. For each of the four it publishes the middle city's figure. With an even number of cities it is the lower of the two in the middle, so half the cities always reach it.
- **Not counted:** [city-states](../SPEC.md#city-states), which have no happiness of their own, and gold from [connections](passage.md#what-a-connection-pays). Opening or closing a road therefore changes one empire's happiness and never what the world expects.
- **Public.** Every empire is told the same figures. They name no city and no owner, and show nothing about which empire is ahead.

A citizen expects 75% of the middle city's figure, plus 1% for each city of the empire after its first. That is the price of a wide empire: every further city asks a little more of all the others.

## Unhappy citizens

| Cause | How many |
| --- | --- |
| Starvation | Those the city's food does not feed, at two each |
| Isolation | One in three, in a city [cut off from the capital](passage.md#what-isolation-changes) |
| Distress | Those its food and production do not provide for |
| Poverty | The same for gold |
| Illiteracy | The same for science |
| Boredom | The same for culture |

- **Providing.** Divide what the city makes by what one citizen expects and round down. That many are content; the rest are unhappy.
- **Relief.** Some buildings ease one cause by a fixed number of citizens on top of their yields: a ledger house illiteracy, a weigh house poverty.
- **Each citizen counts once.** Take the causes in the order above, each from the citizens the earlier ones left over. A city never has more unhappy citizens than citizens.
- **Before upkeep and unhappiness.** Needs, and the census, are measured on what the city would make if everyone were content and its buildings cost no gold. Otherwise lower yields would make more citizens unhappy, which would lower yields again, and a workshop would make a small city poor.

## Happy citizens

- The capital pleases three.
- Every kind of luxury an empire has pleases one in each city it reaches: those in the shared pool in every connected city, those of an isolated city only there. A second source of the same kind adds nothing.
- Some buildings please citizens of their own city, such as a landing.

An unhappy citizen cannot be happy as well, so a city never has more happy citizens than content ones.

## What the score changes

It is taken as an empire's turn opens, from all its cities together, and holds for that whole settlement.

- **Each point below 50** slows growth and the training of settlers by 2%, up to 80%. Only a food surplus shrinks: a shortage stays as it is. Settlers bought with gold arrive as usual.
- **At 35 or less** every city also makes 10% less production, gold, science and culture. The loss is a line of its own in each ledger and adds up with the other percentages there. Food is spared, because growth is already slowed and the loss could starve a city.
- **Surplus:** happy citizens beyond the unhappy ones fill the meter of the next [golden age](golden-ages.md#golden-ages). The combat penalty and rebels come with war.

**Example.** The middle city makes 2.57 gold for each citizen. An empire with two cities expects 76% of that, 1.95. Both its cities make 8 gold and enough of everything else, and no road joins them.

| City | Citizens | Gold provides for | Poverty | Isolation | Happy |
| --- | ---: | ---: | ---: | ---: | ---: |
| Capital | 8 | 4 | 4 | – | 3 |
| Second | 7 | 4 | 3 | 2 | 0 |

Three happy and nine unhappy citizens give a score of 16. Growth and settlers are 68% slower and all yields but food 10% lower. A road takes the two isolated citizens away and pays 4 gold, which provides for two more: 3 to 5 is 30. A weigh house in the second city then provides for the last: 3 to 4 is 37. The 10% is gone and growth is 26% slower.

## Causes and remedies

Every cause in a city comes with at least one remedy. The game tries buildings and hexes out on what the player knows and lists only what lowers both that cause and the city's total:

- the best building the city can start now, and the best one a technology would allow;
- the best hex to put a citizen on.

Isolation always names the road to the capital. An isolated citizen may turn out to be poor or bored as well, and then the road has to be followed by something else. If nothing in the city helps a cause, the game says to make up for it with another kind of luxury, which may please citizens elsewhere in the empire.

The score stands in the top bar and opens into its sum, its costs, every city's share and what citizens expect. Beside a choice, the change in happy and unhappy citizens stands with the change in yields. What closing, opening, damaging or repairing a link would do ends with the score it leads to, because every city feels that. The event log tells when a penalty begins or ends.

A forecast uses the census in force. When a new one falls between now and the next settlement, it can still shift.

## Computer rivals

A rival reads its own cities and the public census, like the player. It adds what a choice does to happiness to what it yields.

- **Worth of a citizen.** While the empire is short of balance, one more happy citizen or one fewer unhappy one is worth twice what an average citizen makes. Beyond balance it is worth half of that, because the empire will grow into it. The rival counts each city with one more citizen than it has, and one more unhappy citizen per city as a margin.
- **Luxuries.** A new kind counts for every city it would reach. Its worth therefore grows with the empire, and falls when citizens are already content.
- **Roads.** A road outlasts any shortage, so the citizens it contents always count for four times what an average one makes. The rival judges the city at six citizens or more, as if its needs were met.
- **Settling.** A new city asks more of all the others. The rival counts a quarter of that loss, because the city outgrows its first years. A settler it has already paid for still settles where the land is worth it. While training is slowed, a rival thinks again every turn about a settler it has in the queue.

**Why these values.** With what a citizen makes counted once, rivals stayed below balance and did little about it. Counted three times, every mine that contented somebody looked more urgent than a road, and cities stayed cut off. The founding loss in full stopped empires at three or four cities. [The measurements](../evidence/rp-028.md#what-it-does-to-a-campaign) show the choice.
