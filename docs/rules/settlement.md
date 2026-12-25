# City settlement

What happens to an empire's accounts at the start of its turn, with a worked example precise enough to test. [Round order](../SPEC.md#round-order) says when this runs. The numbers in the example belong to the fixture, not the campaign balance tables, except the growth formula, which is the starting value for both.

## Order

Settle one empire completely before the next actor acts.

1. **Observe connections.** Recompute every city's [connection](passage.md) once. Use that answer for the whole settlement.
2. **Collect.** Compute every city's yields from the state before this settlement. Record each source in the ledger.
3. **Pay.** Add income and subtract upkeep. If the treasury would fall below zero, apply the [shortfall rule](../SPEC.md#resources-and-trade).
4. **Resolve cities**, in stable city ID order: food and growth, then production, then border growth.
5. **Resolve the empire:** research, culture, faith, great people, golden age progress and timers.
6. **Refresh units:** healing, then movement.

Anything completed in steps 4 and 5 changes yields from the *next* settlement. It never adds a second payout to this one. A new citizen is assigned immediately and works from the next settlement. Completed units appear in the city, or on the nearest legal hex if it is full, and can act this turn. Queries, previews, saves and loads never settle anything.

## Growth

Each citizen eats two food. The surplus fills a store. A city of population `p` grows when the store reaches

`12 + 8 × (p − 1) + (p − 1)²`

which is 12, 21, 32, 45 and 60 for the first five sizes, 165 at size 10 and 525 at size 20. Subtract the cost and keep the remainder. A shortage drains the store; at an empty store the city loses one citizen, never the last one.

## Fixture: `first-city`

One empire, one city, no upkeep, no other yields. The city centre gives 3 food, 2 production and 1 gold. The first citizen works a river tile worth 3 food. The second works a hill worth 2 production. The queue holds one storehouse costing 16 production, whose [effect](../adr/0002-content-effects.md) is +2 food in its city.

| Settlement | Food surplus | Food stored | Population after | Production added | Production stored | Gold |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 4 | 4 | 1 | 2 | 2 | 1 |
| 2 | 4 | 8 | 1 | 2 | 4 | 2 |
| 3 | 4 | 0 | 2 | 2 | 6 | 3 |
| 4 | 2 | 2 | 2 | 4 | 10 | 4 |
| 5 | 2 | 4 | 2 | 4 | 14 | 5 |
| 6 | 2 | 6 | 2 | 4 | 2 | 6 |
| 7 | 4 | 10 | 2 | 4 | 6 | 7 |

The city grows at settlement 3 and finishes the storehouse at settlement 6, keeping 2 production. The extra food first arrives at settlement 7.

Also exercise these variants:

- Inspect the city and preview the next settlement repeatedly. Nothing changes.
- Empty the queue. Production converts to nothing, and End Turn reports the empty queue as an unresolved decision.
- Move the only citizen to the hill. The surplus is 3 − 2 = 1 food and production rises to 4.
- Replace the river tile with a 0-food tile and remove the centre's food. The store never goes below zero and the last citizen survives.
