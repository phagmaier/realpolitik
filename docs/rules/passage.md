# Passage and isolation

The signature twist on Vox Populi's city connections. Vox Populi already routes connections through foreign land only with open borders, and makes unconnected cities unhappy. This game raises the stakes in two ways: passage can be granted link by link, and a city that is cut off loses access to the empire's shared resources. The fixture's small numbers are test data, not campaign balance.

## Links

Roads and railways are built hex by hex. A **link** is an unbroken run of road or rail between two *places*: a city, a port, a junction, or a point where the owner of the land changes. Its cost is the number of hexes entered, halved and rounded up for a run that is entirely rail, and at least 1. Two working ports can also share a sea link. An active internal trade route between two cities counts as a link between them until it ends or is plundered.

A link's controller is the owner of the land under it. Links on unowned land have no controller.

An empire can use a link if it is complete, undamaged, not blockaded and permitted:

- its own links and uncontrolled links: always;
- a city-state's links: while at peace with it;
- another empire's links: with open borders, or with a **passage right** for that link. A passage right is cheaper and narrower than open borders. It covers connections only, not units, and both sides can sell, refuse or let it expire separately.

War between two empires ends open borders and passage rights between them.

## Finding a route

1. Pick the least total cost usable path from the capital to the city. Break ties by fewer links, then lexicographically by the sequence of stable link IDs **from the capital**. The capital is always connected at zero cost. No path means isolated.
2. A closure, grant, expiry, repair, completed bypass, blockade or change of owner affects the next query and order, not just the next round. Simultaneous scheduled changes take effect together before recalculating. A grant ending at the start of round N is valid through round N − 1. Output already settled is never reversed.
3. Preview a change using only the links and rights the asking empire knows about, without committing anything. Show affected cities, changed cost, lost or regained benefits and the known obstruction. Do not invent certainty about an unobserved road or reveal an unseen army. Using a link gives notice of its interruption, not sight of the surrounding area.

## What isolation changes

| Outcome | Connected | Isolated |
| --- | --- | --- |
| City's own food, production, science, culture and faith | Continue | Continue |
| Connection gold | Paid at each settlement | None |
| Strategic and luxury resources | Uses the empire's shared pool | Uses only resources from its own tiles |
| Resources from its own tiles | Added to the pool | Withheld from the pool |
| Unhappy citizens | None from this cause | One per three citizens, rounded down |
| Existing units and buildings | Unaffected | Kept |

- An order that needs a missing resource cannot start. One already started pauses with its progress and its reserved resource kept. The city can work on something else meanwhile.
- Withholding resources can put the rest of the empire over its limit. The [shortage rule](../SPEC.md#resources-and-trade) then applies: nothing is disbanded, but affected units cannot heal or upgrade.
- Isolation alone never removes citizens, units, buildings or ownership. Its unhappiness counts like any other, so a badly run empire can still suffer unrest.
- Previews, saves, loads and repeated queries never pay income.

## Fixture: `closed-pass`

A is the capital, B a workshop city of six citizens, P a pass and Q a second crossing. A rival controls `p2` and initially grants a passage right. The empire controls every other link.

| ID | Endpoints | Cost | Initial state |
| --- | --- | ---: | --- |
| `p1` | A–P | 1 | Complete |
| `p2` | P–B | 1 | Complete |
| `q1` | A–Q | 2 | Complete |
| `q2` | Q–B | 2 | Unbuilt |

B adds 3 production and 2 science at each settlement. Its connection is worth 4 gold. Two iron from A's mines are in the shared pool; B has none of its own. No spending, growth or other income. Totals start at zero. The scripted order that completes `q2` stands for the end of paid construction, not an instant build.

| Step, then settle once | Route from A | Iron B can use | Total production / science / gold | Isolation unhappiness |
| --- | --- | ---: | --- | ---: |
| 1. Leave the pass open | `p1,p2`, cost 2 | 2 | 3 / 2 / 4 | 0 |
| 2. Rival withdraws passage | None | 0 | 6 / 4 / 4 | 2 |
| 3. Finish `q2` while closed | `q1,q2`, cost 4 | 2 | 9 / 6 / 8 | 0 |
| 4. Rival restores passage | `p1,p2`, cost 2 | 2 | 12 / 8 / 12 | 0 |

Also exercise these variants:

- Preview step 2 twice. Totals, rights, clock, random state and observations stay unchanged. Anyone but the controller attempting the closure is refused with the same guarantees.
- Finish the bypass **before** the closure. B reroutes without a missed payment, a double payment or a paused order. If both paths cost 2 with two links, `p1,p2` wins regardless of input order. Block either remaining link while the pass is closed and B is isolated; repair reconnects it.
- Start a unit that needs iron at B, then close the pass after partial progress. The unit pauses with its iron reserved, and later production goes to another item. Reopen the pass and finish from the preserved amount exactly once.
- Give B an iron mine of its own. While isolated, B can use that iron and A cannot.
- Save after step 2 and resume to step 4. Events, route, iron, unhappiness and totals match uninterrupted play. Letting the grant expire gives the same isolation without another order.
- Reject malformed content, including duplicate IDs, missing endpoints and nonpositive costs, naming the offending field before replacing a playable world. A valid map with no route is not malformed.
