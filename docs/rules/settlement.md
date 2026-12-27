# City settlement

What happens to an empire's accounts at the start of its turn, with a worked example precise enough to test. [Round order](../SPEC.md#round-order) says when this runs. The numbers in the example belong to the fixture, not the campaign balance tables, except the growth formula, which is the starting value for both.

## Order

Settle one empire completely before the next actor acts.

1. **Observe connections and happiness.** Recompute every city's [connection](passage.md) once, and from it the empire's [score](happiness.md). Use both for the whole settlement, and report them with the city.
2. **Collect.** Compute every city's yields from the state before this settlement. Record each source in the ledger.
3. **Pay.** Add income and subtract [upkeep](treasury.md#upkeep). If the treasury would fall below zero, apply the [shortfall rule](treasury.md#shortfall).
4. **Resolve cities**, in stable city ID order: food and growth, then production, then border growth.
5. **Resolve the empire:** research, culture, faith, great people, then the [golden age meter and celebrations](golden-ages.md) and timers.
6. **Refresh units:** healing, then movement.

Anything completed in steps 4 and 5 changes yields from the *next* settlement. It never adds a second payout to this one. A new citizen is assigned immediately and works from the next settlement. Completed units appear in the city, or on the nearest legal hex if it is full, and can act this turn. Queries, previews, saves and loads never settle anything.

## Yield ledger

Count the center and worked tiles once. A bonus per worked improvement, such as production for each mine, counts only those with a citizen on them. Add flat bonuses to that base, then apply the sum of the percentages once. A loss to [unhappiness](happiness.md#what-the-score-changes) is one of those percentages. Keep hundredths through consumption, growth, queue changes, overflow and the treasury. See the [worked production example](../adr/0002-content-effects.md#worked-example).

A building changes its own city. Technologies, policies and a golden age affect every city of the empire. An effect with several conditions needs all of them in the same snapshot. A golden age that a scenario starts in round 1 lasts through round 10, and the settlement that opens round 11 is without it. One that the meter brings begins in step 5, after collection, so it raises the next ten settlements. Forecasts are for the next settlement and change with it at both ends. A one-time grant belongs to the empire: a workshop grants one free worker on completion, not again when another workshop is built or the first is replaced. A preview can predict the worker but cannot claim it.

## Growth

Each citizen eats two food. The surplus, less what [unhappiness](happiness.md#what-the-score-changes) takes of it, fills a store. A city of population `p` grows when the store reaches

`12 + 8 × (p − 1) + (p − 1)²`

which is 12, 21, 32, 45 and 60 for the first five sizes, 165 at size 10 and 525 at size 20. Subtract the cost and keep the remainder. A shortage drains the store. When the store cannot cover the whole shortage, it empties and the city loses one citizen, never the last one.

## Citizens

A new city has one citizen. Each citizen works one available tile in the city's [territory](../SPEC.md#first-expansion) within three hexes, and the city center is always worked as well. Hexes are addressed by column and row from zero, and odd rows sit half a hex to the right.

By default the governor fills the tiles with the highest total yield first. Ties go to more food, then more production, then the lowest column, then the lowest row. Locking a tile puts a citizen there ahead of the governor's choice. A city never holds more locks than citizens and releases the oldest first, so locking a second tile moves an only citizen. Releasing a lock hands that citizen back to the governor at once, who may well leave it where it is. Only a locked tile can be released.

Locking or releasing moves at most one citizen. Preview either as the whole city as it would be afterwards, worked out by the same rule: which tile gains the citizen, which loses it, and the yields, growth and current work that follow. Looking changes nothing, and every figure shown is the one the next settlement uses.

**Example.** The capital of [the rival opening](../../scenarios/rival.json) is making a storehouse. Its one citizen works column 4, row 2 for 3 food. Locking column 3, row 4, worth 2 food and 1 production, takes the citizen from there. The city makes 1 food less and 1 production more, so it grows in 4 turns instead of 3 and finishes the storehouse in 6 instead of 8. Releasing the tile sends the citizen back and reverses every figure.

## Production

A settlement's production goes to the first item in the queue. Each item keeps its own progress when the queue changes. A settlement completes at most one item; the remainder waits as overflow and joins the first item at the next settlement. With an empty queue, that settlement's production is lost, but existing progress and overflow stay. This stops a city from banking production without choosing what to build.

A city needs four citizens to add a settler to its queue. One already queued may stay and move within the queue when the city has fewer, because training another settler takes a citizen. While it is first in too small a city it pauses: it keeps its progress and any overflow, but that settlement's production is lost, as with an empty queue. The player can put other work ahead of it. Checking the whole queue instead would refuse that change until the settler was removed. A unit whose [strategic resource](resources.md#too-little) runs short pauses in the same way.

A **process** turns production into another yield instead of making something. It never finishes, so it can only be last in the queue. While it is first, each settlement collects a share of that settlement's production as the other yield, rounded down to a hundredth. The city ledger shows the share as its own line. Stored overflow is not converted; it waits for the next item. Day labor pays 25% in gold: a city making 10 production and 2 gold with 4 overflow collects 4.50 gold and still has 4 overflow.

**What a choice would change.** Beside each choice stands the difference between two ledgers of this city, both worked out from what the player sees now: one without the item and one with it finished. Food counts what is left to grow on after the citizens eat. The change in happy and unhappy citizens stands with the yields.

- A building is added to the city, with the governor free to move citizens. A free worker is promised only while the grant is unpaid.
- A settler takes its citizen and releases surplus locks.
- A process is compared with an empty queue, so its gain shows even while it runs.
- A unit that needs a [strategic resource](resources.md#who-can-use-it) shows the one it will occupy. Other units change nothing here and show only their time.

The time is as if the item were next, with the progress and overflow it already has.

**Example.** On founding, the capital of [the rival opening](../../scenarios/rival.json) can add a worker in 9 turns, a storehouse in 8 for 2 more food, or a workshop in 15 for 3 more production and a free worker. Day labor pays 0.50 gold for as long as it runs. A settler needs four citizens first.

## Fixture: `expand`

Start with one settler and no discoveries. At three science per settlement the first farm unlocks in round 5. Build a workshop and train a worker. Use both civilians to improve the capital's land. Send two settlers east along the same row, founding at columns 5 and 9, exactly four hexes apart. By round 60 the empire should have three cities, two workers and all eight ancient technologies. A second workshop must not create another worker.

## Fixture: `first-city`

One empire, one city, no upkeep, no other yields. The city center gives 3 food, 2 production and 1 gold. The first citizen works a river tile worth 3 food. The second works a hill worth 2 production. The queue holds one storehouse costing 16 production, whose [effect](../adr/0002-content-effects.md) is +2 food in its city.

| Settlement | Food surplus | Food stored | Population after | Production added | Production stored | Gold |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 4 | 4 | 1 | 2 | 2 | 1 |
| 2 | 4 | 8 | 1 | 2 | 4 | 2 |
| 3 | 4 | 0 | 2 | 2 | 6 | 3 |
| 4 | 2 | 2 | 2 | 4 | 10 | 4 |
| 5 | 2 | 4 | 2 | 4 | 14 | 5 |
| 6 | 2 | 6 | 2 | 4 | 2 | 6 |
| 7 | 4 | 10 | 2 | 4 | 6 | 7 |

The city grows at settlement 3 and finishes the storehouse at settlement 6, keeping 2 production. The extra food first arrives at settlement 7. Between those two settlements the player queues a workshop costing 30 production, because an empty queue would lose settlement 7's production.

Also exercise these variants:

- Inspect the city and preview the next settlement repeatedly. Nothing changes.
- Empty the queue. Production converts to nothing, and End Turn reports the empty queue as an unresolved decision.
- Move the only citizen to the hill. The surplus is 3 − 2 = 1 food and production rises to 4. Release the hill, and the citizen returns to the river tile: 4 food and 2 production again.
- Replace the river tile with a 0-food tile and remove the center's food. The store never goes below zero and the last citizen survives.
