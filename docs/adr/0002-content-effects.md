# 0002 — One effects system for all rules content

Accepted as a delegated engineering decision on 2026-12-25. The first implementation covers the [worked example](#worked-example). Extend the vocabulary only when another rule needs it.

## Problem

A technology, building, policy, belief, promotion, wonder, corporation, congress measure and civilization ability all do the same thing: change a rule for someone while something holds. The [content targets](../SPEC.md#content-targets) call for hundreds of them.

Vox Populi shows the cost of handling each kind separately. Its data fills over 260 separate tables of per-kind details: 106 for buildings, 61 for beliefs, 56 for policies and 45 for civilization traits. Immunity to isolation is [coded twice](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvCity.cpp#L21513-L21518), once as a trait and once as a policy. AI preferences are a further set of hand-written weights per entry.

## Decision

Rules content is JSON data. Every entry holds a list of effects, and one evaluator in `crates/sim` applies them all. An effect has these parts:

| Part | Choices |
| --- | --- |
| Kind | `yield`, `stat`, `grant`, `unlock` or `permit` |
| Target | This city, all cities, the capital, tiles or units matching a filter, the empire, or trade partners |
| Amount | A flat number or a percentage, optionally *per N* of a counted thing, such as citizens or allied city-states |
| Conditions | A list from a fixed vocabulary, all of which must hold: terrain, resource, building, connected, at war, golden age, era, religion and similar |
| Duration | While the source is held, for N rounds, or once |

- `yield` changes an amount per settlement. `stat` changes anything else numeric: strength, movement, sight, healing, slots, supply, votes. `grant` happens once. `unlock` makes other content available. `permit` turns a named rule on or off, such as crossing ocean or ignoring isolation.
- **One stacking rule.** Add every flat amount, add every percentage, then multiply once. Store yields in hundredths. Order of acquisition never matters.
- **No scripting and no free-form expressions.** The vocabulary is a closed Rust enum, validated on load. Extending it is a code change with a test.
- **Named rules are the escape hatch.** An ability the vocabulary cannot express names a rule implemented in Rust, with its own test, text and value estimate for rivals. Keep these under one entry in ten. The lab reports the share; crossing it means the vocabulary is missing something.
- **Sources are kept.** Each result carries the list of effects that produced it. Ledgers, previews, tooltips and the handbook read that list, so explanations cannot drift from the rules.
- **Rivals reuse the evaluator.** They value an entry by applying its effects to a hypothetical copy of their own observed situation. Leader personality scales categories, not individual entries.

## Worked example

These cases are the acceptance tests for the first implementation. A city works tiles worth 10 production, including two mines.

| Source | Effect | Contribution |
| --- | --- | --- |
| Worked tiles | Base | 10 |
| Workshop (building) | +3 production in this city | +3 |
| Metal casting (technology) | +1 production per worked mine | +2 |
| Guild charter (policy) | +10% production in all cities | +10% |
| Golden age | +20% production while active | +20% |

The result is (10 + 3 + 2) × 130% = **19.50**. Multiplying percentages in sequence would give 19.80, which is wrong. Also check:

- Losing the workshop gives (10 + 2) × 130% = 15.60, and the ledger drops exactly one line.
- Acquiring the five sources in any order gives the same total and ledger.
- The golden age effect stops at its last round without another order.
- A `grant` of one free worker pays once across save, load, preview and losing and regaining its source.
- An unknown kind, condition or reference fails on load and names the entry and field.
- Adding a sixth source of a kind already supported needs a content change only.

## First content file

[Rules](../../content/rules.json) uses stable entry IDs. Production costs live with buildings and civilian training; a scenario's `buildings` override costs for worked examples. `sources` gives the empire starting effects. Building yields target their city; technologies, policies and golden ages target all owned cities. The source supplies the duration, so a timed source cannot leave one of its bonuses running. There is one golden age entry; its optional `cost` gives it a [meter](../rules/golden-ages.md) and needs rules for happiness. One `celebration` entry says how long a city celebrates, from what size it asks and how long it waits. Its effects hold in the celebrating city only and may only change `growth`, unconditionally. That stat is a percentage of a food surplus and adds up with the slowdown of unhappiness. A [process](../rules/settlement.md#production) lists percentage yields too, but as shares of the city's production, applied after every other effect.

A technology names its era, science cost and ordered prerequisites. Each `unlock` is an unconditional flat one, targeting an improvement or a building marked `requires_unlock`. Each such target needs exactly one unlocking technology. For the [opening](../SPEC.md#first-expansion), improvement entries specify terrain, work time and flat yields. A scenario, an order and a save name an improvement by its entry ID; a new one needs a content change only. The map draws any without a symbol of their own as a small building. An effect counts the worked tiles with one improvement through `"per": {"worked_improvement": "mine"}`.

A `road` entry gives only the rounds a hex takes. There can be one, it needs an unlock like any improvement, and it has no effects: [what a road does](../rules/passage.md#laying-roads) is a rule, not a yield. Workers build it with the same order as an improvement, but no deposit or effect may name it, because a road lies beside the improvement of a hex and does not replace it.

A `resource` entry names its kind (`bonus`, `luxury` or `strategic`) and the improvement that connects it. Its flat yields join that improvement's own when the work finishes on a deposit. A training entry may name one strategic resource as `needs`, and each unit kind has at most one training entry, so the unit's kind says [what it occupies](../rules/resources.md#who-can-use-it).

An improvement marked `only_on_deposit` can be built only where it connects a deposit. A resource's `found` lists the climates it occurs in, any feature it needs and how many deposits a world should hold. The ground follows from the improvement that connects it. Only the generator reads `found`; a scenario puts a deposit wherever that improvement can stand.

A `natural_wonder` entry gives its ground, mountain or coast, and its climates. Its effects are flat yields that its hex has from the start.

A building may name its `upkeep`, the gold it costs each turn. That is a field and not an effect, because it is owed at settlement and [what cannot be paid for closes](../rules/treasury.md#shortfall). A building that yields gold may not have any. One `upkeep` entry, without effects, gives the rates for units and roads: how many units are free, the gold for each one more, and how many road hexes cost 1 gold. Rules without it charge for neither.

One `happiness` entry, without effects, gives the rates for [happiness](../rules/happiness.md): how often a census falls and the smallest city it counts, what citizens expect of the median, how many the capital and each luxury please, and what a low score costs. Rules without it have no happiness. A building answers through two kinds of `stat`: `{"stat": "happiness"}` pleases so many citizens of its city, and `{"stat": {"ease": "poverty"}}` relieves so many of that one cause. Both take a flat amount.

A `ruins` entry is one thing that ruins may hold. It has one effect, paid to whoever enters: `{"pay": "gold"}` adds to a store once, where `yield` would add to every settlement; `chart` shows the land within so many hexes; `{"grant": "citizen"}` adds to the capital. One entry must pay gold, so that there is always something any finder can use. [Things to find](../rules/finds.md#ruins) says who gets what.

A `connection` entry applies to each city that [reaches its capital over links](../rules/passage.md#what-a-connection-pays). It may only change yields. An effect counts the city's citizens in whole groups through `"per": {"citizens": 3}`.

A project records its worker, hex, improvement and rounds left. On completion add the entry's yields to the tile as it is then, once. A save lists each finished improvement as a hex and an ID, never the resulting yields, so a feature that changed the same hex survives. It lists every road with its condition, those from the setup included, because damage can change them. A fixture tile's yields already include any listed `improvement`; it belongs to the setup and is not saved as a change.

A civilization names itself, its [cities](../SPEC.md#cities) in a list that starts with the capital, and the works the list was compiled from. City names are unique across all civilizations, and none starts with "New" or contains a number, which the game adds when a list runs out. Its effects stay empty until abilities arrive with RP-035.

Grants pay once per source ID across the empire. Keep the record of payments even if the source or a worker goes away. It is not a unit roster: a paid worker may await space, while a trained worker was never a grant.

`lab explain <scenario> --city <id>` shows current yields after the last step. Settlement reports keep the ledger from collection, before growth and completion. Lines start with worked tiles, then contributions in entry ID order, with percentages shown as percentage points. The [settlement rules](../rules/settlement.md#yield-ledger) define the timing.

Version 1 allows up to 65,535 effects in the file, each worth up to 65,535 units or percentage points. Individual limits alone would let stacked worker grants exceed the empire counter. With both limits even an all-grant file fits, and a city can retain exact hundredths when every worked tile qualifies for every bonus. A restored grant history must account for the workers paid, including grants from sources no longer held.

## Trade-offs

- **An embedded scripting language** would express anything, but rivals and tooltips could not read it, and replays would depend on script behavior.
- **Typed fields per content kind**, the approach above, start simple and end with the same mechanic built several times.
- **This design** costs more before the first building works, and some abilities will need a vocabulary extension first. Evaluate naively at first. Cache only after [measurement](0001-headless-rust.md#replay-is-a-debugging-tool-not-multiplayer-infrastructure) shows a need, and keep the naive path as the test oracle. The [first measurement](../evidence/rp-016.md#what-to-cache) shows none yet.
