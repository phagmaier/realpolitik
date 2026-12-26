# Owner build 1

The owner played [M1](../TASKS.md#milestones) on 2026-12-25 and sent this feedback. It is design direction, not a list of confirmed defects. The *Today* column is what the code did at `dae2b6a`; the last column says where each point is handled.

**Overall.** Get as close as possible to the gameplay, depth, pacing and feel of Civilization V with Vox Populi, keeping this game's own identity and network. Nothing seemed wrong, but the build feels unpolished. The 2D historical atlas stays. The world in it should feel alive and distinctive, not like a working board-game prototype.

## Turn rhythm and controls — high priority

| Asked for | Today | Handled by |
| --- | --- | --- |
| Moves that last several turns, continue by themselves, ask when obstructed, and can be canceled or replaced | A distant click walks as far as it can this turn, then the destination is forgotten | RP-039 |
| Optional move to the next unit that needs orders | Enter goes there, once per decision | RP-040 |
| Release a citizen from a tile | A locked tile stays locked | RP-042, moved up from RP-030 |
| Scouts that explore by themselves | Only computer rivals do | RP-041 |
| Fewer clicks and repeated orders | Sleeping units wake when a game is loaded | RP-039, RP-040 |
| Ending a turn as natural as in Civilization V | One button, but every idle unit needs its own visit | RP-040 |

## City management — high priority

| Asked for | Today | Handled by |
| --- | --- | --- |
| Production benefits beside each choice | Name and turns; cost and effects only on hover | RP-043 |
| Clear consequences of moving a citizen | Total change in yields, not which tile loses its citizen or what happens to growth | RP-042 |
| Banners with citizens, growth, production and time left | Name and citizens | RP-043 |
| Original city names | "Capital", "City 2", "Empire 2" | RP-044; the other peoples in RP-026 and RP-035 |
| Several cities without opening each one | The overview lists each city's current work but cannot change it | RP-050; governor in RP-030 |

## Map and presentation — high priority

| Asked for | Today | Handled by |
| --- | --- | --- |
| Better camera near the edges | [59% of the map view](rp-015-overview.png) is blank at round 40. Centered near a corner of a full-size world it would still be 54%, so the small map is not the only cause | RP-045 |
| Yield figures that do not overlap; detail that suits the zoom | Figures shrink to 10 points, below the spec's 13, and run together | RP-045, moved from RP-023 |
| Subtle shading of territory | Borders only | RP-045 |
| Better unexplored land and fog | Blank, or washed out and hatched | RP-045, then RP-049 |
| Varied forests, hills, coasts and grassland | One small symbol per hex | RP-049, once RP-024 and RP-025 settle which land exists |
| Improvements in the landscape | Badges at the foot of a hex | RP-049 |
| Cities that grow visibly | One symbol for every size | RP-049 |
| A minimap | None | RP-047, with the first large worlds |

## Exploration and expansion

| Asked for | Today | Handled by |
| --- | --- | --- |
| A settler lens | The panel says only whether spacing bars this hex | RP-048 |
| Discoveries that change expansion plans | Nothing to find but land and rivals | Already RP-025, now measured |
| Geography that matters to settling, development and strategy | Terrain yields and movement | Already RP-024 and [A3](../SPEC.md#acceptance), now also checked in RP-032 |
| No hidden information in advice | Previews already use only the player's observation | A rule for [standing orders](../SPEC.md#standing-orders) and RP-048 |

## Feedback and game feel

| Asked for | Today | Handled by |
| --- | --- | --- |
| Notice founding, growth, new land, finished work, discoveries, first meetings and new turns | Text alerts for one turn; units jump to where they end | RP-046 |
| Newly unlocked options with a discovery | Names the discovery only | RP-046 |
| Instant movement and animation controls | No motion and no settings | RP-040 adds settings, RP-046 the controls |
| A history of notifications | Alerts disappear | RP-046 |
| Original sound cues | None; planned for M8 | RP-051. Music and the remaining cues stay in M8 |

## Decisions

- **No separate M1.5.** The same work is the [first group of M2](../TASKS.md#what-build-1-asked-for). A milestone would add a review of its own and gain nothing. The owner can replay the opening when the group is done.
- **These tasks come before RP-018.** They change no rule a computer rival follows, so the proof that faster planning leaves decisions alone works just as well afterwards. RP-018, RP-019, RP-024 and RP-031 do not depend on them and can go ahead at any time.
- **Land is redrawn after the world exists.** Drawing forests and coasts first would mean drawing them twice. Final art, music and balance stay where they were.
- **The [questions for future builds](../SPEC.md#owner-builds)** are now part of acceptance.
