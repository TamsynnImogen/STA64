# PR #2405: ODF: Roots replace weapons carry subsystem state; build hardpoint remainder

Evidence grade for every row: read from the executable or the Fleet Operations hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `transferStats`: systems | FO3, FO4, Roots | a replacement's systems started whole and on | each system the new unit has takes the old system's health as a share of the old maximum, its online state, its permanent-disable flag and its timed disable; one the old unit lacks arrives offline and comes back on the next update | the hooks' stat transfer copies the five system records |
| `transferStats`: slow | FO3, FO4, Roots | a slowing effect stayed with the old unit | copied onto a new ship, the same share of its speed | the hooks' effect copy scales the speed limit by the class speeds |
| `transferStats`: recrew | Roots | a pending recrew was dropped | it stays pending on the new unit when that unit can recrew | the Roots hook copies the pending flag |
| `buildHardpoint`: exit leg | A2, FO3, FO4, Roots | a new ship left level along the node's horizontal axis to STA64's clear circle | it flies along the node's own axis, climbing or diving with it, for a little more than the two units' radii; an end point that lies over the yard's collision outline is still moved further out along the heading (STA64's own rule, #2406), so a ship from an upward node over the yard climbs out at a slant | the build output queue moves the craft along its own forward axis |
| default rally height | A2, FO3, FO4, Roots | the yard's origin height | the height of the yard model's centre, for new and repaired ships alike (builders only) | the rally point is taken from the yard's bounding-sphere centre |
