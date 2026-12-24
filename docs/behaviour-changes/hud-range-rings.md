# PR #2638: Range rings of weapons, systems and building sites

Evidence grade for every row: read from the hooks, static. No frame of the originals was compared.
Inferred, not measured: a craft with `clearsFog = 0` has the sensor ring too.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `showRange`, colour of the ring | Fo3, FleetOps4, Fo4 | light blue, translucent | red; dark purple in Fo3 | the hooks use fixed colours |
| `showRange`, `visibleRange` with several craft selected | Fo3, FleetOps4, Fo4 | every selected craft got a ring with the first craft's radius, also one without the weapon | each craft that carries an equivalent of the button's weapon (same `classLabel`, `ordName` and `buttonSlot`) gets one ring, by the keys of the first such weapon in its list, special or regular | the hooks look the weapon up per craft, by that test |
| `visibleRange` of zero or below | Fo3, FleetOps4, Fo4 | the weapon's `range` was drawn | taken as written: zero draws nothing, a negative value the ring of its absolute value | the hooks do not test the value |
| `showRange` on a greyed button | Fo3, FleetOps4, Fo4 | no ring | the ring is drawn | the hooks ask only where the pointer is |
| Weapon icons of the selected-unit panel | Fo3, FleetOps4, Fo4 | no ring | the ring of the first weapon in the craft's list that is equivalent to the icon's, so two equivalent weapons both show the first one's; none for a foreign craft out of sight (STA64's own guard); a special weapon's once it is researched (Fo3: only `showOnlyIfHasTech` weapons wait) | the hooks draw it |
| Sensor and weapons system of the selected-unit panel | Fo3, FleetOps4, Fo4 | no ring | own craft: scan range in green; longest weapon range in cyan, longest regular weapon range in red | the hooks draw them |
| Building in placement | Fo3, FleetOps4, Fo4 | no ring | `rangeScan` in faint green, longest regular weapon range in red | the hooks draw them |

Armada I, stock Armada II and Native draw no such rings, as before.
