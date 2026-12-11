# PR #1708: hardpoint target keys follow each game's rule

Evidence grade for every row: read from the executable, static (Armada I,
stock Armada II, both Fleet Operations hook builds). The Roots engine's own
routines were not compared yet.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `hullTargetHardpoints`, `criticalTargetHardpoints` (beam aim) | Sta1Classic | beams rolled to hull or critical aimed at those key nodes | the beam ends at the target root; the keys no longer count toward the beam-target gate or the beam digest | Armada I does not read the keys |
| `criticalTargetHardpoints` (mine aim) | Sta2Classic | a mine steered to the critical key's node | a mine rolls a hit location and steers to that location's node nearest the target centre; crew and hull locations go to the root | stock Armada II does not read the key |
| `hullTargetHardpoints` (drawn beam end) | Sta2Classic (interim) | the end was a node of the hull key chosen by the shot hash | the node of the rolled location's list nearest the muzzle (the display location is rolled from the shot hash over the target's hit weights) | stock Armada II does not read the key; the roll at fire time is still TODO |
| extra and assimilated weapons (firing node) | Sta2Classic | fired from the unit centre | fire from the first weapon slot's node | the original uses the first slot's node when no extra-weapon list applies |
| `extraWeaponHardpoints` | Sta1Classic, Sta2Classic | n/a (not parsed) | not read, ignored on purpose | neither game reads it |
