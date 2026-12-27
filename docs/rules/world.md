# The generated world

One seed makes one 80 × 52 world: its land, climates and rivers, [things to find](finds.md), and a place for eight empires and 16 city-states. Every step uses whole numbers and random streams named after their purpose, so a seed and a rules file give the same world on every machine. A change to the generator may give a seed another world; saves are safe, because they hold the land itself.

Ranges and coasts matter more here than in most games of this kind. A city is only as well connected as the [roads](passage.md) that reach it, so the land has to offer passes worth holding.

## Land

- **Continents.** Between 37 and 44% of the hexes are land; about one world in 250 has a little more. There are two to five continents, a continent being a landmass of 120 hexes or more, and none holds more than 65% of the land. Smaller ones are islands. The outer two hexes of the map are always water.
- **One sea.** Water that land closes in is filled, so ships will be able to reach every shore from every other.
- **Mountains** form long ranges, about 9% of the land. **Hills** cover about 23%, many of them at the foot of a range.
- **Passes.** Where mountains would cut a landmass in two, or close off a valley, the thinnest part of the range becomes hills. Everyone on a landmass can therefore reach everyone else on foot, often through one gap.
- **Water** is all `coast` for now. The hexes beside land yield more than the open sea. Whether the two differ for ships is decided with ships.

## Climate

Each land hex has one climate. It decides yields and what can grow, never movement or sight.

| Climate | Where | Share of land |
| --- | --- | --- |
| Tropical | Near the middle rows | The rest, by latitude |
| Temperate | Between the tropics and the cold | The rest, by latitude |
| Steppe | The next driest land after the deserts | About 17% |
| Desert | The driest land outside the coldest and wettest rows | About 11% |
| Cold | Near the top and bottom edges | The rest, by latitude |

**Woodland** covers about 23% of the land, more of it in the tropics and none in deserts.

A **feature** is something special on a plain. A hex has at most one:

- **Marsh:** the wettest temperate or tropical plains beside a river.
- **Floodplain:** every desert plain beside a river.
- **Oasis:** a few desert plains away from rivers and the sea.

## Yields

Food, production and gold before any improvement, as `food / production / gold`:

| Climate | Plain | Hill | Woodland |
| --- | --- | --- | --- |
| Temperate | 2 / 0 / 0 | 0 / 2 / 0 | 1 / 1 / 0 |
| Tropical | 1 / 0 / 1 | 1 / 1 / 0 | 2 / 0 / 0 |
| Steppe | 1 / 1 / 0 | 0 / 2 / 0 | 1 / 1 / 0 |
| Desert | nothing | 0 / 1 / 0 | does not grow |
| Cold | 1 / 0 / 0 | 0 / 1 / 0 | 1 / 1 / 0 |

A marsh adds 1 food, a floodplain 3 food, and an oasis 2 food and 1 gold. Water beside land gives 1 food and 1 gold, open sea 1 food, and mountains nothing.

An ordinary hex is worth two in all and a feature three, so a river through a desert is the best land in it. These are starting values. They were [weighed again](../evidence/rp-025.md#the-lands-yields) with deposits on the map and kept: every climate gains about as much from its deposits. Weigh them once more when the [pacing](../SPEC.md#pacing) is measured.

## Rivers

Rain gathers from hex to hex and runs downhill to the sea. Where enough has gathered it is a river, so rivers begin in the hills, join and grow. None ends inland. Wet climates and mountains feed them; a desert has only the rivers that cross it. A river runs between two hexes and [slows whoever crosses it](../SPEC.md#exploration).

## Starts

A **homeland** is a start and three more city sites that its empire can reach. Every world meets all of these rules:

| Rule | Measure |
| --- | --- |
| Food and production | The 18 hexes within two of the start give at least 18 food and 6 production. |
| Room to grow | Three more sites lie within eight steps on foot. Each has at least 12 food and 3 production within two hexes. |
| No overlap | Starts are at least 11 hexes apart. All 32 homeland sites and all 16 city-states are at least four apart, so none [bars another](../SPEC.md#cities). |
| A way out | Units can walk from the start to the sea. |
| Neighbors | At least one other empire's start can be reached on foot. |
| Two luxuries | The first city can work one. One of the three other sites can work a different one. |
| Deposits | The first city can work four to eight of any kind. |

All of these deposits lie where a worker can walk to from the start, never across water.

- **Neighbors** is our own addition. An empire alone on an island would meet nobody until ships arrive, and closing a pass needs someone on the other side.
- **Fair starts.** Starts are chosen for being alike, not for being the best: each is as close as possible to good land, better than 70% of the possible starts. The richest places are left to find. Empires are placed as far apart as the land allows and then dealt to the seats at random, so the player's seat is no better or worse than another. The seed also deals out [which city-state](../SPEC.md#city-states) stands where.
- **City-states** go where they have most room, on ground that can feed a city.

## When no world fits

Each seed gets 20 attempts, each with its own random streams. An attempt also fails if it has no ground for eight [natural wonders](finds.md#natural-wonders) or for two deposits of any resource on land that some empire can walk over. The rules file must also hold two kinds of luxury for every empire, so its 24 kinds allow up to twelve empires. If none meets every rule, the generator stops and names the seed and the rule that stopped its closest attempt. It never relaxes a rule. The previous campaign is untouched.

**Example.** `lab generate --seed 7 --empires 40` asks for more empires than any world can hold. It prints no map and reports: `seed 7: no world in 20 attempts; the closest one broke the rule: starts that do not overlap`.

## In a scenario

A tile takes `"climate": "desert"` and `"feature": "oasis"`. Left out, the climate is temperate and there is no feature. They are names only: the tile's listed yields already include everything on it. Only a plain can have a feature. The hex panel names both, as in "Desert oasis" or "Tropical marsh", and leaves out "temperate". A tile can also hold a [find](finds.md#in-a-scenario).
