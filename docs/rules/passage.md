# Passage and isolation

The signature twist on Vox Populi's city connections. Vox Populi already routes connections through foreign land only with open borders, and makes unconnected cities unhappy. This game raises the stakes in two ways: passage can be granted link by link, and a city that is cut off loses access to the empire's shared resources. The fixture's small numbers are test data, not campaign balance.

## Links

Workers lay roads hex by hex, and later railways. A **link** is an unbroken run of road between two *places*. A place is a city, a junction, a dead end, or a point where the owner of the land changes. A city center always counts as road. A road hex whose road neighbors are not exactly two is a junction or a dead end.

A link lies on one owner's land, and its controller is that owner. Links on unowned land have no controller. Because a border falls between two hexes, a road that crosses one is two links that meet there.

- **Cost** is the number of steps along the link. A step across a border counts for the land on both sides, so each crossing makes a route one dearer.
- **Name.** A link is named after one of its ends: the road hex there and the next hex along or outside it, as in `5,2>4,2`. Of its two ends it takes the earlier, by column and then row. The name changes when that end does.
- **Condition.** A link is `damaged` if any of its hexes is, and otherwise `complete`. Nothing damages a road before pillaging arrives in M3; until then only a setup can list a damaged one.
- **Rings.** A run that comes back to the place it left joins nothing and is no link.

**Example.** A straight road runs from city A at column 2 to city B at column 8. A rival owns the hex at column 5, and nobody owns those beside it. That makes five links: A's land, an unowned hex, the pass, another unowned hex, and B's land. Each costs 2, so the route costs 10: six steps and four borders.

Later systems add to this. A railway costs half as much, rounded up and at least 1. Two working ports share a sea link. An active internal trade route counts as a link between its two cities until it ends or is plundered.

An empire can use a link if it is complete, undamaged, not blockaded and permitted:

- its own links and uncontrolled links: always;
- a city-state's links: while at peace with it;
- another empire's links: with open borders, or with a **passage right** for that link. A passage right is cheaper and narrower than open borders. It covers connections only, not units, and both sides can sell, refuse or let it expire separately.

War between two empires ends open borders and passage rights between them.

### Laying roads

- **Where.** A worker lays a road with the ordinary `improve` order, on its empire's own land or on land nobody owns. Foreign land is refused. A city center has its road from the start. A road lies beside any improvement or deposit and changes neither.
- **When.** [Stone cutting](../../content/rules.json) unlocks it. A hex takes two settlements, like a farm. Repairing a damaged road takes as long as laying one.
- **What it pays.** A finished road counts from the next settlement on, and for units and orders at once. If a border grows over the hex meanwhile, the work still finishes.
- **Movement.** A step from one sound road hex to the next costs half a move, whatever the terrain. A river between them cancels that, and the step then costs what it would without a road. Bridges may lift this in a later era.

### Rights by order

Only a link's controller can grant or withdraw passage, and only to an empire it has met. A new grant replaces the old one for that link and empire. A grant may name the round it ends: `"until": 3` is valid through round 2. Until deals arrive in M4, these are scripted orders. A city-state's links need no right, so it cannot grant one and a setup cannot list one.

A right covers the ground of the link as it was when granted, step by step, because roads around it will change:

- If a new junction splits the link, both parts stay covered.
- If the open end of the link is later joined to more road, every crossing there is covered. Road its controller lays beyond that needs its own right.
- Each link is ordered separately. Renewing or withdrawing one leaves the right over the others that meet it, for the crossings that exist by then.
- If the controller lays road beyond the open end, the right covers only part of the longer link. Both sides see it marked `partly`. It opens nothing until the uncovered part is granted too, or until a junction at the old end splits the link again. The controller can withdraw it.

A setup lists rights under `passage_rights`, naming links by the rule above. The controller then knows the link it has opened, including the road just beyond its border.

## What an empire knows

An empire works out links from the road it has seen, hex by hex. It never learns of a road, or of its condition or owner, from a link it cannot see.

- **Always informed.** An empire knows the present state of road in sight, road it has a right over, and road its routes use now. Everything else is as it last saw it.
- **Routes use only links the empire knows.** A shorter road built out of sight changes nothing until someone sees it. Otherwise the route itself would give the road away.
- **Finding out.** If a route would use a road that has been damaged, or claimed by someone else, out of sight, the empire learns that at once and the route is found again. A repair out of sight goes unnoticed until the road is seen.
- **A right shows its road.** Whoever holds one knows the covered hexes, their owner and any road that meets them. A covered hex seen for the first time also shows its terrain, yields, improvement and deposit. Both sides therefore see the same link. A right taken back before the holder's first turn tells it nothing.
- **Contact.** Learning whose road it is counts as meeting that empire, just as seeing its land does. This is one-sided: the other empire learns nothing. An earlier rule hid the controller until contact, but an empire that sees foreign land has already met its owner.
- **Orders and previews** treat an unknown link exactly like one that does not exist.
- **Rights** are known to the two empires they concern and to nobody else.

## Finding a route

1. Pick the least total cost usable path from the capital to the city. Break ties by fewer links, then by the sequence of link names **from the capital**, comparing columns before rows as numbers. The capital is always connected at zero cost. No path means isolated.
2. A closure, grant, expiry, repair, completed bypass, blockade or change of owner affects the next query and order, not just the next round. Simultaneous scheduled changes take effect together before recalculating. A grant ending at the start of round N is valid through round N − 1. Output already settled is never reversed.
3. Preview a change using only the links and rights the asking empire knows about, without committing anything. Show affected cities, changed cost, lost or regained benefits and the known obstruction. Do not invent certainty about an unobserved road or reveal an unseen army. Using a link gives notice of its interruption, not sight of the surrounding area.

**Previewing a change.** Ask what one link would do with passage given or withdrawn, or in another condition. The answer lists each of the asking empire's own cities whose connection or [resources](resources.md#example) would change, as the whole city would be afterwards: route and cost, yields and isolation. If they move the empire's [score](happiness.md#what-the-score-changes), say what it becomes, since that touches cities the answer does not list. Anyone may ask about a link it knows, whoever controls it. A route that relies on a link the empire is not informed about is marked uncertain. A route in use never is. A controller sees what closing a link does to its own cities, never what it does to others.

**The known obstruction.** An isolated city names the links that stand in its way: those that cannot be used on the route with the fewest such links, ties going to the usual order. In the [fixture](#fixture-closed-pass) that is `5,2>4,2` while the pass is closed. The bypass has a gap, so it is no way round yet; once finished and then damaged it also lacks one link, but it is longer. If no known links lead to the city, it names none.

## What a connection pays

A connected city other than the capital earns 2 gold at each settlement, plus 1 for every three citizens, rounded down. Six citizens earn 4. The gold is a [content entry](../adr/0002-content-effects.md#first-content-file) with its own lines in the city's ledger, so percentages on that city's gold apply to it.

- Counting in threes, like isolation below, makes one step easy to remember: every third citizen is worth a gold while connected and is unhappy while not.
- Vox Populi also counts the capital's size. We leave that out, so the ledger of a city depends on that city alone.
- [A road costs](treasury.md#upkeep) the owner of the land 1 gold for every two hexes. Four hexes are therefore paid for at once, and every three citizens pay for two more. A longer road can still be worth it for the resources it shares and the citizens it contents. All these are starting values.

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
- Withholding resources can put the rest of the empire over its limit. The [shortage rule](resources.md#too-little) then applies: nothing is disbanded, but unfinished units wait and affected units cannot heal or upgrade.
- [Resources](resources.md) says which deposits count and how the pool is divided.
- Isolation alone never removes citizens, units, buildings or ownership. Its unhappiness counts like any other, so a badly run empire can still suffer unrest.
- Previews, saves, loads and repeated queries never pay income.
- Count the unhappy citizens from the city's size when the settlement observes its connection, before it grows.
- **A city nobody has linked yet is isolated.** That includes every city but the capital in a world without roads. Reports say so plainly rather than leaving it out, because it is the reason to build the first road. [Happiness](happiness.md#unhappy-citizens) counts its unhappy citizens like any others.

## Fixture: `closed-pass`

A is the capital at column 2, B a workshop city of six citizens at column 8, both on row 2. A road joins them through a pass at column 5 that belongs to a rival, who initially grants a passage right. A second road runs round the south along row 4 and lacks one hex, column 5, where a worker stands.

| Way | Links | Cost |
| --- | --- | ---: |
| The pass | `2,2>3,2`, `4,2>3,2`, `5,2>4,2` (the rival's), `6,2>5,2`, `7,2>6,2` | 10 |
| The bypass, once finished | `1,3>2,4`, `2,4>1,3`, `8,2>8,3` | 12 |

B adds 3 production and 2 science at each settlement, from a workshop and a ledger house. Its connection is worth 4 gold by [the ordinary rule](#what-a-connection-pays). Two iron from A's mines are in the shared pool; B has none of its own. No spending, growth or other income. Totals start at zero. The worker begins the missing hex in round 1, so the road is there for the third settlement. The setup also needs a settler for the first empire; it stands idle at A.

| Step, then settle once | Route from A | Iron B can use | Total production / science / gold | Isolation unhappiness |
| --- | --- | ---: | --- | ---: |
| 1. Leave the pass open | The pass, cost 10 | 2 | 3 / 2 / 4 | 0 |
| 2. Rival withdraws passage | None | 0 | 6 / 4 / 4 | 2 |
| 3. The bypass is finished | The bypass, cost 12 | 2 | 9 / 6 / 8 | 0 |
| 4. Rival restores passage | The pass, cost 10 | 2 | 12 / 8 / 12 | 0 |

The totals are those of the first version of this fixture, which listed four abstract links. Only the names and costs of the routes differ.

Also exercise these variants:

- Preview step 2 twice. Totals, rights, clock, random state and observations stay unchanged. Anyone but the controller attempting the closure is refused with the same guarantees.
- Finish the bypass **before** the closure. B reroutes without a missed payment, a double payment or a paused order. Of two ways with equal cost, the one with fewer links wins, then the one whose names come first, regardless of input order. Damage any remaining link while the pass is closed and B is isolated; repair reconnects it.
- Start a unit that needs iron at B, then close the pass after partial progress. The unit pauses with its iron reserved, and later production goes to another item. Reopen the pass and finish from the preserved amount exactly once.
- Give B an iron mine of its own. While isolated, B can use that iron and A cannot.
- Save after step 2 and resume to step 4. Events, route, iron, unhappiness and totals match uninterrupted play. Letting the grant expire gives the same isolation without another order.
- Reject malformed setups, including road on a mountain and a right over a link that does not exist, naming the offending field before replacing a playable world. A valid map with no route is not malformed.
