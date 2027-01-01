# PR #3030: Ships that tow or cloak do not cut across a nebula from its margin

Evidence grade: STA64's own rules for routes; the original goes round by the nebula's `pathing_cost`, towing or cloaked
or not.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| route of a ship that tows or is cloaked, from and to places close beside a nebula that would end the tow or the cloak (`disableWeapons`, `disableCloak`; the margin of `NEBULAE_PATHING_SAFETY_COEFFICIENT`) | Armada II, Fleet Operations 3.x and 4, Roots (tow); all (cloak) | margin and nebula cost the same, so the way across the nebula could be the cheapest | the margin costs a quarter of what the nebula costs; the ship flies along the margin | one touch ends the tow or the cloak |
| a group move under way when a member starts to tow or cloak | same | followers still flew to points on the way, laid down when the move was ordered, inside such a nebula | those points are left out; the place at the destination stays | same as for a move ordered afterwards |
| a nebula a mission moved and then removed, for ships that tow or are cloaked | same | the height of its map position decided for both places where it still acts | each place counts by its own height | the effect goes by the height of each place |
| a group move at warp with moves queued behind it that come back to the same destination | Armada II, Fleet Operations 3.x and 4, Roots | followers passed the first destination at warp | they end their warp there, as their leader does | the group stays together |
