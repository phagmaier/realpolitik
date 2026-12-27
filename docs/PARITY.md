# Vox Populi parity

Which Vox Populi systems this game matches, adapts or skips. The [owner contract](SPEC.md#campaign-contract) asks us to match its systems, depth and pacing, so changing a **match** to **adapt** or **skip** needs a reason here, and dropping a system needs the owner's approval. The spec owns our rules; this file owns coverage.

- **Match:** same mechanic and similar depth, with original names, numbers, text and code.
- **Adapt:** same purpose, deliberately different rule.
- **Skip:** not in this release.

Links point to the 5.5.1 release tag. Unlinked descriptions come from the base game or general knowledge and were not checked in the source. [Milestones](TASKS.md) say when each system lands.

## Empire and cities

| System | Vox Populi | Ours | Milestone |
| --- | --- | --- | --- |
| Turn structure | Each player's accounts [settle when its turn starts](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvPlayer.cpp#L34529) | Match. [Rules](SPEC.md#round-order) | M1 |
| City growth, specialists, citizens | Steep [growth curve](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/DefineChanges.sql#L139-L156); specialists cost [more food each era](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/Tech/EraChanges.sql) | Match. [Rules](SPEC.md#cities) | M1, M5 |
| Settlers and expansion | Settlers [use up population](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvCity.cpp#L30196); more cities raise [technology and policy costs](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/WorldChanges.sql#L1-L10) | Match. [Rules](SPEC.md#cities) | M1, M2 |
| Border growth | [Culture claims tiles](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvCity.cpp#L17211) at rising cost; gold buys them | Match. [Rules](SPEC.md#cities) | M1 |
| Conversion processes | A city can [turn production into another yield](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvCity.cpp#L21044-L21055); its AI [reconsiders one every time](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvCityStrategyAI.cpp#L1074-L1080) | Match, starting with gold. [Rules](rules/settlement.md#production) | M1 |
| Gold investment | Gold [invests in buildings](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvCity.cpp#L11678) instead of finishing them | Match. [Rules](rules/treasury.md#what-gold-buys) | M2 |
| Treasury and upkeep | Units, buildings and roads cost gold each turn; an empty treasury [costs units](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvTreasury.cpp#L71-L83) | Match, but buildings close first. [Rules](rules/treasury.md) | M2 |
| Happiness | [Ratio of happy to unhappy citizens](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvPlayer.cpp#L20873-L20902), driven by needs measured against a [world median](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%281%29%20Community%20Patch/Database%20Changes/Defines/CoreDefineChanges.sql#L557-L589) | Match. [Scores](SPEC.md#happiness) and [rules](rules/happiness.md) | M2 |
| Golden ages, city celebrations | Happiness [fills a meter](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvPlayer.cpp#L25213) | Match. A luxury has to reach the city, and pleases it as a novelty once. [Rules](rules/golden-ages.md) | M2 |
| Great people | Ten kinds, now with [separate counters](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/CustomModOptionChanges.sql#L5-L17) and a [diplomat](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/Units/NewGreatPeople.xml) | Match. [Rules](SPEC.md#golden-ages-and-great-people) | M5 |
| Wonders | World and national wonders; losers of the race get [a consolation](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/DefineChanges.sql#L158-L166) | Match. [Rules](SPEC.md#cities) | M5 |

## Knowledge, belief and culture

| System | Vox Populi | Ours | Milestone |
| --- | --- | --- | --- |
| Technology graph | [82 technologies, 163 links](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/Tech/TechTreeSweeps.sql#L1-L171); [catch-up discount](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvPlayer.cpp#L17712) | Match. [Rules](SPEC.md#technology) | M1–M6 |
| Policy trees | Nine trees [opening in threes](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/Policies/PolicyTreeChanges.sql#L1-L31) | Match. [Rules](SPEC.md#policies-and-ideology) | M2, M4, M6 |
| Ideologies and public opinion | Three ideologies from [18 policies or three finished trees](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/DefineChanges.sql#L310-L312) | Match. [Rules](SPEC.md#policies-and-ideology) | M6 |
| Religion | [Five kinds of belief](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/Beliefs/NewBeliefs.xml); [pressure spreads by distance and trade](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvReligionClasses.cpp#L551-L590) | Match. [Rules](SPEC.md#religion) | M2, M4 |
| Tourism and influence | [Influence levels](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/DefineChanges.sql#L320-L334) from tourism against culture | Match. [Rules](SPEC.md#culture-and-tourism) | M5 |
| Great works and archaeology | Themed collections; [sites from past events](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvGame.cpp#L13295) | Match. [Rules](SPEC.md#culture-and-tourism) | M5 |

## Resources and trade

| System | Vox Populi | Ours | Milestone |
| --- | --- | --- | --- |
| City connections and isolation | Routes [need open borders](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvAStar.cpp#L2418-L2465) abroad; isolated cities [grow unhappy](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvCity.cpp#L21504-L21545); a connection [pays gold](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvTreasury.cpp#L235) by the size of the city and the capital | **Adapt.** The signature twist: passage rights per link, and isolated cities lose the shared resource pool. Gold counts [the city's size alone](rules/passage.md#what-a-connection-pays). [Rules](rules/passage.md) | M2, M4 |
| Strategic, luxury and bonus resources | Shortage [stops healing](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/CustomModOptionChanges.sql#L47) | **Adapt.** As above, the pool depends on connection. A queued unit already holds its iron. [Rules](rules/resources.md) | M2, M3 |
| Trade routes | [Limited slots](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvTradeClasses.cpp#L5469) from buildings and technology | Match. [Rules](SPEC.md#resources-and-trade) | M4 |
| Monopolies and corporations | [World-share thresholds](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%281%29%20Community%20Patch/Database%20Changes/Defines/CoreDefineChanges.sql#L108-L109); [eight corporations](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/Corporations/CorporationChanges.sql#L13-L70) | Match. [Rules](SPEC.md#resources-and-trade) | M6 |

## Foreign affairs

| System | Vox Populi | Ours | Milestone |
| --- | --- | --- | --- |
| Diplomacy and deals | [Separate opinions, approaches and war aims](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvDiplomacyAI.cpp#L466-L521) | Match. [Rules](SPEC.md#empires) | M4 |
| Vassals | [From the medieval era](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/Tech/EraChanges.sql), by [capitulation or choice](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvTeam.cpp#L9997) | Match. [Rules](SPEC.md#empires) | M6 |
| City-states | Requests, influence and diplomats; [no gold gifts](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/DefineChanges.sql#L278) | Match. [Rules](SPEC.md#city-states) | M4 |
| Espionage | Agents [build networks](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/Espionage/SpyPassiveBonuses.xml) that fund missions | Match. [Rules](SPEC.md#espionage) | M6 |
| World congress | [Sessions](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/WorldCongress/CongressChanges.sql) with [votes from many sources](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvVotingClasses.cpp#L4046-L4240) | Match. [Rules](SPEC.md#world-congress) | M6 |

## War

| System | Vox Populi | Ours | Milestone |
| --- | --- | --- | --- |
| Combat math | [Strength ratio](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvUnitCombat.cpp#L3117-L3160) on 100 health | Match the shape, with our own curve. [Rules](SPEC.md#damage) | M3 |
| One unit per hex | [Limit of one](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvGlobals.cpp#L1489) per kind | Match. [Rules](SPEC.md#war) | M1, M3 |
| Movement and fog | Terrain, river crossings, roads and unit sight | Match. [Exploration](SPEC.md#exploration), [later movement](SPEC.md#war) | M1, M2, M3 |
| Promotions, upgrades, healing | [Healing by territory](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/DefineChanges.sql#L89-L92) | Match. [Rules](SPEC.md#war) | M3 |
| Supply limit and war weariness | [Limit from cities and population](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvPlayer.cpp#L17341) | Match. [Rules](SPEC.md#war) | M3 |
| Sieges, annexing, puppets, razing | [Puppet or annex](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvCity.cpp#L19546-L19600) after capture | Match. [Rules](SPEC.md#cities-under-attack) | M3 |
| Barbarians | [Camps](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvBarbarians.cpp#L584) that raid and steal | Match. [Rules](SPEC.md#war) | M3 |
| Navy, air and nuclear war | Naval melee and ranged, carriers, aircraft, missiles | Match. [Rules](SPEC.md#war) | M3, M6 |

## World, rivals and endings

| System | Vox Populi | Ours | Milestone |
| --- | --- | --- | --- |
| Map, ruins, natural wonders | Generated maps with start biases. [Each region gets its own luxury](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%281%29%20Community%20Patch/Core%20Files/Overrides/Includes/AssignStartingPlots.lua#L7614), and natural wonders [stand apart](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%281%29%20Community%20Patch/Core%20Files/Overrides/Includes/AssignStartingPlots.lua#L5897). Ruins give the first empire to enter [a random reward it can use](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvPlayer.cpp#L13623) | Match, on one map size. [World](rules/world.md), [things to find](rules/finds.md) | M2 |
| Civilizations | 43, each with [four unique components](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/DefineChanges.sql#L11) | **Adapt.** Eight at release, more later as data. [Rules](SPEC.md#content-targets) | M2, M4 |
| Rival planning | [Grand strategy](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvGrandStrategyAI.cpp#L240-L424) down to [tactics](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvTacticalAI.cpp#L709-L785) | Match the layers, with our own planner. [Rules](SPEC.md#computer-rivals) | Every |
| Difficulty | [Declared bonuses tied to events](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Database%20Changes/Difficulty/DifficultyChanges.sql#L48-L156) | Match, and disclose every bonus. [Rules](SPEC.md#computer-rivals) | M7 |
| Domination win | Hold [every original capital](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvGame.cpp#L12028-L12090) | Match. [Rules](SPEC.md#endings) | M7 |
| Culture win | [Influence over everyone, ideology, content public and a final project](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvGame.cpp#L9507-L9550) | Match. [Rules](SPEC.md#endings) | M7 |
| Diplomatic win | [Required votes scale with the world](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvGame.cpp#L5696-L5780) | **Adapt.** Same idea, simpler formula. [Rules](SPEC.md#winning-the-diplomatic-vote) | M7 |
| Science win | Launch program and ship components | Match. [Rules](SPEC.md#endings) | M7 |
| Score win | Highest score at the turn limit | Match. [Rules](SPEC.md#endings) | M7 |

## Playing the turn

| System | Vox Populi | Ours | Milestone |
| --- | --- | --- | --- |
| Queued moves and automation | [Queued moves carry on by themselves](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvUnitMission.cpp#L58), and units can [explore](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvHomelandAI.cpp#L2807) or work unattended | Match. [Rules](SPEC.md#standing-orders) | M2 |
| Locking and releasing citizens | Choosing a worked tile [frees its citizen](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvCityCitizens.cpp#L2485); choosing the center resets them all | Match. [Rules](SPEC.md#cities) | M2 |
| City names | [A list for each civilization](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvPlayer.cpp#L4699) | Match, shuffled so that a name does not reveal a count. [Rules](SPEC.md#cities) | M2 |
| City banners, city list, notification log and minimap | [Banner](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%281%29%20Community%20Patch/LUA/CityBannerManager.lua), [list](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%282%29%20Vox%20Populi/Core%20Files/Overrides/CityList.lua), [log](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%281%29%20Community%20Patch/Core%20Files/Overrides/NotificationLogPopup.lua), [minimap](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/%281%29%20Community%20Patch/Core%20Files/Overrides/MiniMapPanel.lua) | Match, with our own layout. [Rules](SPEC.md#interface) | M2 |
| Advice on city sites | The AI [scores sites](https://github.com/VoxPopuliTeam/Vox-Populi/blob/Release-5.5.1/CvGameCoreDLL_Expansion2/CvPlayer.cpp#L48200); the base game marks some for the player | **Adapt.** Give the reasons and the unknowns, not only a mark. [Rules](SPEC.md#interface) | M2 |

## Skipped

| System | Reason |
| --- | --- |
| Random and city events | Optional in Vox Populi, hard to balance and to explain. |
| Multiplayer, hotseat and pitboss | Excluded by the owner. |
| Other map sizes, game speeds and advanced starts | One well-tuned setup first. |
| Scenarios, achievements and mod kit | Outside this release. |
| 3D presentation and animated leaders | A readable 2D atlas suits the target hardware. |
