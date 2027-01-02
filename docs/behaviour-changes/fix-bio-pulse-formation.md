# PR #3057: The bio pulse forms up, charges its main unit and then fires

Evidence grade: read from the executables, static, except where a row says it is STA64's own. Armada II family (stock
Armada II, Fleet Operations 3.x and 4, Roots). Armada I has no such weapon.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| bio pulse, order | Armada II family | starts where the ships are, with every supporter in range of the main unit | the ordered supporters take their places on a circle behind the main unit (`formationRadius`, `formationBehind`), then the group flies into range in formation; with too few in the order, the nearest in range join (STA64's own) | the fleet routine |
| `battleOrdnance`, `frigateOrdnance` | Armada II family | not read; one sustained beam to the target | every supporter fires the first at the main unit, which fires the second at the target | the same |
| `mainDelay` | Armada II family | counted from the order | counted from the supporters' shots, once all stand in their places | the same |
| bio pulse, distance | Armada II family | ended when the target left the range by a third | once the main unit has fired, no distance ends it | the same |
| bio pulse, a ship lost | Armada II family | went on with fewer ships while enough were near | the ships left form up again and charge again; ends below the least number | the same |
| bio pulse, another order | Armada II family | the main unit's pulse ran on through a move; the supporters were not bound | another order to any ship of the group ends it for all; so does a stop (STA64's own) | the same |
| aiming a bio pulse with several ships selected | Armada II family | one order for each slot the ships have the weapon in | one order to all of them | the group is made from the whole selection |
| `multiReqClass#`, `multiReqMin#`, `multiReqMax#` of a bio pulse | Armada II family | the first two rows only; no minimum meant 4, no maximum 8 | every row, as for a fusing weapon: no minimum is 0, no maximum the minimum; the main unit is of the row with the smallest minimum | the same |
| bio pulse, several main units ordered | Armada II family | every one fired with the same supporters | the ships are divided into groups, each supporter in one | the same |
| ships at a bio pulse | Armada II family | kept their alert and autonomy | do not move or use specials of their own accord; red alert once near enough; both come back at the end | the same |
| bio pulse, what stops it under way | Armada II family | the main unit's weapons going down, a stasis on it or the target, and a target that cloaks or changes sides ended it | none of these does; the target's loss, a lost or captured main unit, and a cloak that switches specials off do | the same |
