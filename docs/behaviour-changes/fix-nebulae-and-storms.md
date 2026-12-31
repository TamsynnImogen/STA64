# PR #00: Nebulae hold systems off longer, and ion storms end each other

Evidence grade for the Armada II family (A2, FO3, FO4, Roots) in every row: read from the executable, static. Native
follows it by STA64's own choice where it is named.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `disableWeapons`, `disableCrew` | A2, FO3, FO4, Roots | off only while the craft is inside | off for a second longer, as the sensors already were; the craft's special weapons are off for that time too, and the system icons show it | the engine's disable timer |
| `disableWeapons`, `disableCrew`, `disableSensors` on a damaged system | A2, FO3, FO4, Roots | on again on leaving, or when the sensors' second was over | on again once it is repaired in full, so damaged life support goes on costing crew until then | the engine brings a system back only when it is whole |
| `disableWeapons` | A1, A2, FO3, FO4, Roots, Native | held the fire of every craft | spares freighters, and colony ships in every game but Armada I (no such class) | the nebula routine asks for the class |
| `repairValue` | A2, FO3, FO4, Roots | damaged systems only | also destroyed ones, which work again once whole | the nebula routine repairs all systems below their maximum |
| Nebula built by a script or a replacement | A2, FO3, FO4, Roots, Native | drawn, no effect | acts on the craft inside it; routes do not reckon with it yet | a nebula takes its cells when it is built, whoever builds it |
| Overlapping ion storms | A2, FO3, FO4, Roots, Native | each ran its own time | a new one makes every storm whose centre it covers shrink at once | the engine closes them when it makes the new one |
| Ion storm that no weapon made (map, script, replacement) | A2, FO3, FO4, Roots, Native | stood for ever, unchanged and harmless | grows, harms, holds for its `lifeTimer`, shrinks and goes; with no `lifeTimer` right after growing | the storm runs its life itself |
