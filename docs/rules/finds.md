# Things to find

The [generated world](world.md) holds deposits, natural wonders and ruins. Each should give a reason to look further or to settle somewhere else. A find shows once its hex has been seen, and nothing in a yield, preview or refusal hints at one before that.

## Deposits

There are 40 [resources](resources.md): 10 bonus, 24 luxury and 6 strategic. Every one of them lies somewhere in every world. A [content entry](../adr/0002-content-effects.md#first-content-file) lists the climates a resource is found in, any feature it needs and about how many deposits a world holds.

| Improvement | Ground | Gives | Resources |
| --- | --- | --- | --- |
| Farm | Plain | 2 food | Wheat, rice, millet |
| Mine | Hill | 2 production | Copper · silver, jade, lapis lazuli, turquoise, amber · iron, coal, saltpeter, uranium |
| Pasture | Plain | 1 food, 1 production | Cattle, sheep · horses |
| Plantation | Plain | 1 food, 1 gold | Dates · wine, olives, cotton, sugar, tea, coffee, indigo, incense, silk, saffron |
| Camp | Woodland | 1 food, 1 gold | Deer, boar · furs, ivory, honey, cinnamon, lacquer, musk |
| Quarry | Hill | 2 production | Stone · salt, marble, obsidian |
| Well | Plain | 1 production, 1 gold | Oil |

- **Learning them.** Farms and mines come with the technologies that already gave them. Furrows adds the pasture, stone cutting the quarry, tallies the camp, canals the plantation and surveying the well.
- **Only on a deposit.** Pastures, plantations, camps, quarries and wells can be built only on a deposit they connect. Farms and mines can go on any suitable hex.
- **Replacing.** A worker can replace an improvement with the one that connects the hex's deposit. The old one works until the new one is finished, then its yields go. Without this rule a farm laid before anyone knew plantations would waste a luxury for good.
- **Growing toward them.** When a city claims land with its culture, a deposit counts with the yields it will add, so a vineyard two hexes away comes before an ordinary field.
- **Everything shows.** Coal, oil and uranium can be seen from the first round, although nothing uses them yet. Which technology reveals them is decided with the [technology graph](../TASKS.md#knowledge-and-government).
- **Nothing lies in the sea** until there are ships to work it.

### Where they lie

- **Luxuries keep together.** All deposits of one kind lie within eight hexes of one center. An empire therefore has some of its own kind to spare and lacks most others, which is what makes them worth trading.
- **Two for every start.** The first city can work one luxury, and one of the homeland's other three cities can work another kind. This is one of the [start rules](world.md#starts).
- **Strategic and bonus resources** are spread as evenly as the land allows.
- **Fair starts.** Counting every kind, the first city can work four to eight deposits. Before there was an upper limit, one start in 200 worlds had 19 and others three.
- **Never missing.** Each resource has at least two deposits that some empire can walk to, however poor the world is in its kind of land.
- No deposit lies on a homeland site or a city-state.

## Natural wonders

A natural wonder takes the place of a mountain or a stretch of water beside land. No unit enters it and nothing is built on it, so it never closes a way that was open. Citizens work it like any other hex, without an improvement, and it yields about twice as much as an improved field.

There are twelve, and eight of them stand in each world. They lie at least ten hexes apart and out of reach of every homeland site and city-state, but always where someone could walk to and found a city beside them.

| Natural wonder | Where | Yields |
| --- | --- | --- |
| Mount Etna | Temperate mountain | 3 food, 2 production |
| Meteora | Temperate mountain | 4 culture, 1 gold |
| Mount Elbrus | Cold mountain | 2 food, 3 science |
| Mount Damavand | Steppe mountain | 2 production, 2 culture, 1 science |
| Cappadocia | Steppe mountain | 2 production, 1 gold, 2 culture |
| Ennedi | Desert mountain | 1 food, 4 culture |
| Kerepakupai Meru | Tropical mountain | 3 food, 2 culture |
| Wulingyuan | Tropical or temperate mountain | 2 production, 1 science, 2 culture |
| Ilulissat Icefjord | Water beside cold land | 3 food, 2 science |
| Naruto Whirlpools | Water beside temperate land | 1 food, 4 science |
| Phang Nga Bay | Water beside tropical land | 3 food, 2 gold |
| Skeleton Coast | Water beside desert land | 2 production, 3 gold |

The names are real places. Their position in a generated world says nothing about geography.

## Ruins

About one land hex in fifty holds ruins. The first unit to enter takes what is there, and the ruins are gone for everyone.

| Find | Pays | Useful to |
| --- | --- | --- |
| Hoard | 30 gold | Anyone |
| Charts | A map of the land within five hexes | An empire that has not seen all of it |
| Tablets | 12 science | An empire with something left to learn |
| Relics | 10 culture in the capital | An empire with a city |
| Survivors | 1 citizen in the capital | An empire with a city |

- **What they hold** follows from the campaign's seed, the place and what the finder can use, each equally likely. The map says only that there are ruins. It never says what is in them, and neither does a preview.
- **Any unit** can take them by entering, in the middle of a move as well as at its end. A unit cannot start on ruins, and new units are never placed there.
- **Science** waits as overflow and pays toward research at the next settlement. **Culture** joins what the capital has stored.
- **A map** adds only hexes the finder has never seen, and every river within its reach. It shows land, rivers, deposits, natural wonders and ruins, but not cities, borders, roads or improvements: it is older than those. The land then counts as out of sight, last seen in the round it was found.
- Ruins lie at least four hexes from every start and three from each other. An empire that saw some and lost sight of them remembers them until it looks again, or learns of a road or city there.

**Example.** A scout with 4 movement walks over three plains, and ruins stand on the second. It enters them, takes 30 gold and goes on to the third with 1 movement left. A rival who remembers the ruins still sees them on its map. When its own scout comes within sight, they are gone and it has nothing to collect.

## In a scenario

A tile takes `"wonder": "mount_etna"` or `"ruins": true`. As with everything else on a tile, its listed yields already include the wonder's. A wonder needs the ground its entry names. Ruins need land a unit can enter, without a deposit, improvement or road, and rules that have something to find.

## Computer rivals

A rival judges finds by what it has seen, never by what the generator knows.

- **Sites.** A deposit counts with the yields it will add, and a wonder with those it has. Each kind of luxury the empire has no land with yet adds a fixed 10 for each round until [happiness](../SPEC.md#happiness) gives it a real value.
- **Workers and research.** Connecting a new kind of luxury is worth the same 10, so an empire among vineyards learns to plant them earlier.
- **Explorers** treat known ruins like 20 hexes of unknown land, about as many as a scout sees at once. With ten, a scout beside ruins still walked away from them. The player's exploring units use the same rule.

## In the window

- **Marks.** Every find has a ringed mark at the foot of its hex. Each strategic resource has its own, because a unit needs a particular one. All luxuries share a gem and all bonus resources a basket, because 34 more small drawings could not be told apart at a glance. The hex panel gives the name.
- **Workers.** An improvement that needs a deposit is offered only where it has one, and the improvement that connects the deposit comes first. Replacing another says so.
- **The event log** names what ruins held and each natural wonder when it is first seen.
