# Treasury

Gold pays for keeping what an empire has before it buys anything new. In Vox Populi, too, units, buildings and roads cost gold every turn, an empty treasury [stops at zero and costs units](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvTreasury.cpp#L71-L83), and gold [invests in a building once](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvCity.cpp#L11678). Ours closes buildings before it takes units, and says beforehand which.

## Upkeep

Every settlement charges what an empire keeps. All amounts are [content](../adr/0002-content-effects.md#first-content-file) and starting values.

| What | Costs each turn |
| --- | --- |
| Units | Four are free. Each one more costs 1 gold, whatever its kind. |
| Roads | 1 gold for every two hexes of complete road on the empire's own land, rounded down. |
| Buildings | Each its own amount: 1 for a workshop, cistern or ledger house, 2 for bellows or a survey hall. |

- **Before its first city** an empire pays nothing, because it has no income either.
- **Whose road.** The owner of the land pays, whoever laid the road and whoever travels on it. A rival who holds a pass pays for the road through it. Road on unowned land costs nobody anything, and neither does a damaged one. The road under a city center comes with the city.
- **A building that yields gold has no upkeep.** One figure is easier to weigh than two, and closing such a building could never help. Content that gives it one is refused.
- **Where it shows.** A building's upkeep is a line in its city's gold ledger, taken off after percentages. Units and roads belong to the empire and are listed with its gold.

**Example.** A city's land gives 8 gold and a mint adds 25%. Its workshop costs 1. The city makes 8 × 125% − 1 = 9 gold, not (8 − 1) × 125% = 8.75.

## Shortfall

At each settlement add the income of all cities to the treasury, then pay for units, roads and buildings together. If that would leave less than nothing:

1. **Close buildings**, one after another, until the rest can be paid. The costliest closes first, so that as few as possible do. Among equals the youngest city goes first, then the building whose ID comes first.
2. If every building with upkeep is closed and that was not enough, **one unit leaves**. The newest scout or soldier goes first, then the newest worker, then the newest settler. No unit leaves while the empire has only its free ones.
3. The treasury stands at zero. What is still unpaid is let go. There is no debt.

- **A closed building** stays in its city and costs nothing, but does nothing either, from the next settlement on. The one that closed it has already collected its yields. It cannot be built again, and what it granted once stays granted.
- **Reopening.** Every settlement asks again for all upkeep, that of closed buildings included, and closes only what it cannot pay for. A building reopens by itself as soon as there is enough, and yields again from the settlement after.
- **Nothing waits for the player.** All this happens while the turn opens. The order in which buildings would close is shown at any time, and before a turn ends the game says what the next settlement will close.
- A worker who leaves abandons its job. A unit that occupied a [strategic resource](resources.md#who-can-use-it) gives it back at once.

**Example.** An empire with 2 gold makes 5 and owes 3 for units, 1 for roads, 2 for bellows and 1 each for two workshops, in cities 1 and 2.

| Settlement | Treasury and income | Owed | Closed | Left |
| --- | ---: | ---: | --- | ---: |
| 1 | 2 + 5 = 7 | 8 | Bellows, 2 | 1 |
| 2, income still 5 | 1 + 5 = 6 | 8 | Bellows, 2 | 0 |
| 3, income down to 3 | 0 + 3 = 3 | 8 | Bellows and both workshops, 4 | 0, and one unit leaves |
| 4, income up to 8 | 0 + 8 = 8 | 7, with one unit fewer | None: all reopen | 1 |

Income here is before the buildings' upkeep. Settlement 3 can pay 3 of the 4 gold that units and roads cost. The missing 1 is let go.

## What gold buys

Production has a price of 3 gold. Every price below follows from that, except land, which has [its own](../SPEC.md#first-expansion).

- **Units.** A city can buy any unit it could start to train, for 3 gold per production, whatever is already in its queue. The unit arrives at once on the nearest hex where a trained one would, but cannot move until the next turn. If there is no such hex the order is refused. A settler takes a citizen and needs four, as when trained.
- **Investment.** Gold invested in a building that is in the queue saves half of the production it still needs, in whole units and rounded down, for 3 gold each. What the last item left over counts as paid for the first building in the queue. Waiting changes nothing about that price per production, so there is no best moment to watch for. The building still has to be finished: it never completes before the next settlement.
- **Once per building.** A city remembers the investment until the building stands, even if it leaves the queue in between. A second one is refused.

**Example.** A workshop costs 30 production and has 5. An investment saves 12 of the 25 left and costs 36 gold. Now 18 is enough. At 4 production a turn it takes 4 more turns instead of 7.

A worker costs 54 gold and a settler 108.

## Computer rivals

A rival pays and spends by the same rules.

- **Upkeep is a loss.** It takes the upkeep off the yields of a building, of a worker and of a road. For a road it counts every hex still missing as its own, because borders grow over most of them.
- **Reserve.** It keeps five turns of all its upkeep, including that of whatever its cities are building now, and spends only what is above that. Without a reserve, one closed pass could cost it a building.
- **Shortage.** If ten more turns at its present income would leave the treasury below the reserve, a unit of gold counts as much to it as one of food, three times the usual. It then prefers gold in all it does.
- **Restraint.** It starts nothing whose upkeep, added to that of the work already under way, would empty the treasury within 20 turns. When the new work would end day labor, the gold that brought in counts as lost too. Settlers are exempt, because each soon founds a city that makes gold, and so is a road that brings in at least what it costs.
- **Spending.** Land, an investment and a civilian compete by what they return per gold over [the usual 40 turns](../SPEC.md#opening-economy). An investment returns the production saved and what the building yields in the turns gained. If the best of them is within ten turns of income, the rival saves up for it instead of buying something lesser. It buys no soldiers, as it trains none.
