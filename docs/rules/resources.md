# Resources

Some hexes hold a **deposit** of a resource. Vox Populi adds every improved deposit to one empire-wide total. Here the total depends on the [network](passage.md): connected cities share what they have, and a city that is cut off has only its own.

## Kinds

| Kind | What it does | First example |
| --- | --- | --- |
| Bonus | Makes its hex better once improved. Nothing is shared. | Wheat, on a farm: 1 more food |
| Luxury | Shared. Each kind [pleases a citizen](happiness.md#happy-citizens) in every city it reaches, and a city that [asked for it](golden-ages.md#celebrations) celebrates; spare ones are for trade. | Silver, on a mine: 2 gold |
| Strategic | Shared. Units occupy it for as long as they exist. | Iron, on a mine: 1 production |

A resource is a [content entry](../adr/0002-content-effects.md#first-content-file) that names its kind, the improvement that connects it and the yields its hex gains with that improvement. The [content targets](../SPEC.md#content-targets) say how many there will be.

[Things to find](finds.md) lists all 40 and says where they lie. These yields are starting values. Wheat and iron add half of what their improvement gives by itself, enough to pick that hex first without making a single field decide where to settle. Silver adds a little more because gold buys less than food or production. The other resources follow the same scale: 1 or 2 more for a bonus, 2 for a luxury, and up to 3 for what no unit needs yet.

## Connecting a deposit

- One deposit supplies one unit of its resource. It counts from the settlement that finishes the right improvement on it, whether or not a citizen works the hex.
- It belongs to the city whose land it lies on. Land nobody owns supplies nobody.
- A city standing on a deposit uses it without an improvement, once its empire can build that improvement. Otherwise founding on iron would waste it. The city center's yields stay the same.
- The right improvement can [replace another](finds.md#deposits) that was there first.
- A deposit shows as soon as its hex has been seen. No technology reveals it yet. The map rings it, and fills the mark once the right improvement stands there.
- A setup lists a deposit as `"resource": "iron"` on a tile. As with improvements, the tile's listed yields already include everything on it.

## Who can use it

**The shared pool** is what the capital and every connected city supply. **An isolated city** has only the deposits on its own land, and the pool goes without them.

Each unit that needs a strategic resource occupies one, from the order that puts it in a queue until it is gone:

- **Queueing** the unit reserves its iron. Without any to spare the order is refused. Taking it out of the queue gives the iron back and keeps the progress.
- **A finished unit** goes on occupying the iron, and remembers the city that trained it. A unit that a setup lists has no such city and always counts against the shared pool.
- **Workers** cannot need a resource, because buildings and other effects may grant them without a city paying for it.
- **While a city is isolated**, its own supply serves its own units and queue first. Whatever that does not cover still counts against the shared pool, because that is where the iron came from.
- **Never twice.** An isolated city can start a unit only if it has iron to spare *and* the whole empire does. Its mine may already be supporting a unit that another city trained while they were connected.

## Too little

A mine that is withheld or lost can leave a pool with more users than supply. Nothing is disbanded, but affected units [cannot heal or upgrade](../SPEC.md#resources-and-trade) once M3 brings both, and every unfinished unit that draws on that pool waits.

A waiting unit keeps its progress and its place in the queue, and so its iron. Like a [settler in too small a city](settlement.md#production), it holds up the queue: that settlement's production is lost unless the player puts other work first, which is always allowed. Work resumes from the same amount once there is enough again.

If several units wait for the same iron, all of them wait. The player decides which one to give up, and the rest go on.

## Example

The capital has two iron mines and B, a connected city, has one. The pool holds 3. The capital has trained two swordsmen and B has another in its queue, so none is spare.

| | Pool: supply, used | B: supply, used | What happens |
| --- | --- | --- | --- |
| Connected | 3, 3 | the same pool | B's swordsman goes on. |
| B is cut off | 2, 2 | 1, 1 | B's own mine covers its queue. The work goes on. |
| B is cut off and has no mine of its own; the capital has three | 3, 3 | 0, 0 | B's swordsman waits. Its iron stays reserved, so the capital cannot start another. |
| B is cut off, and all three swordsmen came from the capital | 2, 3 | 1, 0 | The pool is one short. B has a mine but nothing to spare: that iron is already in use. |

The last row is why isolation cannot be used to raise a larger army. When the road opens again, supply and use are both 3.

Every report lists, for each city, the supply, use, spare amount and shortage of the pool it draws on. Previewing a [link](passage.md#finding-a-route) includes them, so the capital is listed too when it would lose a mine. The empire panel shows the shared pool and, apart from it, what each city that is cut off has for itself. Nobody sees another empire's figures.

## Computer rivals

A rival values the yields a deposit adds, so it improves a wheat field before an ordinary one. A new kind of luxury counts for [the citizens it would please](happiness.md#computer-rivals) and [the cities that ask for it](golden-ages.md#computer-rivals). It trains no soldiers until they can fight in M3: until then one would give nothing back for its production.
