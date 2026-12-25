# Passage and isolation

This is the first executable contract for [the connected empire design](../SPEC.md#connections). It specifies player outcomes, not a second game mode. The small numbers and names below belong to the test scenario, not the campaign balance tables.

## Finding a route

1. A link joins two distinct places in both directions. Its travel cost is a positive integer. A link can be open ground infrastructure or a shipping lane between working ports. It must be complete, intact, unblocked and usable by the empire. Its controller always has passage on its own link; another empire needs that controller's grant. Uncontrolled links need no grant. A grant covers transit, not an invitation to attack or automatic commercial exchange.
2. Pick the least total cost usable path to the current seat. Break ties by fewer links, then lexicographically by the sequence of stable link IDs **from the seat**. Each city has at most one selected route, even when multiple paths work. The seat has service at zero cost. Cycles create no income. No path means isolated, not zero-cost travel.
3. A closure, grant, expiry, repair, completed bypass, blockade or change of control affects the next query and order, not just the next round. Simultaneous scheduled changes take effect together before recalculating. A grant ending at the start of round N is valid through round N−1. No retroactive reversal of output already settled.
4. Preview a change on the requesting actor's known links and rights without committing anything. Show affected cities, changed travel cost, lost or regained benefits and the known obstruction. Do not invent certainty about an unobserved road or reveal an unseen army. Operating a route provides notice of its interruption to its users, not sight of the surrounding area. A newly identified alternative is considered automatically.

## What service changes

| Outcome | Connected | Isolated |
| --- | --- | --- |
| Local food, production, research and locally learned practices | Continue | Continue |
| City's network trade income | Earn once at settlement if the exchange is operational | Zero, deal suspended rather than erased |
| Shared practices | Can use eligible practices from the seat's network | Only local practice remains usable |
| Field force drawing from this city | Can replenish at its supply step | Cannot replenish here; existing strength remains |

An order that needs a borrowed practice cannot start while it is unavailable. A started project that requires it pauses with progress intact. The player can choose an eligible project, resume on reconnection or learn it locally. No isolation-only population loss, revolt, destruction, unit deletion or forced cancellation. Existing completed improvements remain. Ended deals do not return upon reconnection. No path discovery, preview, save or load pays income or refills a unit.

## Fixture: `closed-pass`

All links here are surveyed. A is the seat, B a workshop city, P a pass and Q a second crossing. One rival controls `p2`; the empire controls the other links. The rival initially grants passage. Costs are travel costs, not upkeep.

| ID | Endpoints | Cost | Initial state |
| --- | --- | ---: | --- |
| `p1` | A–P | 1 | Complete |
| `p2` | P–B | 1 | Complete |
| `q1` | A–Q | 2 | Complete |
| `q2` | Q–B | 2 | Unbuilt |

B produces 3 work and 2 research locally each settlement. It knows kiln firing locally, borrows precision boring from A and has a trade contract worth 4 coins per serviced settlement. A field force supplied by B starts with 1 of 4 stores and can recover 1 at settlement. No spending, consumption, unrelated income or project completions in this fixture. Begin with zero accumulated work, research and coins. The scripted order to complete `q2` represents the end of paid construction, not a generally available instant build.

| Step, then settle once | Route from A | Available practices at B | Cumulative work / research / coins | Stores |
| --- | --- | --- | --- | ---: |
| 1. Leave passage open | `p1,p2`, cost 2 | Both | 3 / 2 / 4 | 2 |
| 2. Rival closes passage | None | Kiln firing | 6 / 4 / 4 | 2 |
| 3. Finish `q2` while closed | `q1,q2`, cost 4 | Both | 9 / 6 / 8 | 3 |
| 4. Rival restores passage | `p1,p2`, cost 2 | Both | 12 / 8 / 12 | 4 |

Also exercise these variants:

- Preview step 2 twice. Totals, rights, clock, random state and observations stay unchanged. A non-controller attempting the closure is refused with the same guarantees.
- Finish the bypass **before** closure. B reroutes without a missed settlement, duplicated payout or temporary project pause. If both paths cost 2 with two links, `p1,p2` wins regardless of input order. Block either remaining link while the pass is closed and B loses service; repair restores it.
- Start a project at B using precision boring. Close the pass after partial progress. A local project can use subsequent work, but the paused project cannot consume it. Restore service and finish from the preserved amount exactly once.
- Save after step 2 and resume to step 4. The same events, stores, route, practice access and balances must result. Expiry in place of the closure gives the same loss of service without another order.
- Malformed content, including duplicate IDs, missing endpoints and nonpositive costs, is rejected with the offending field before replacing a playable world. A valid disconnected map is not malformed.
