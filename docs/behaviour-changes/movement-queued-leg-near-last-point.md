# PR #2719: A route that ends beside the ship is flown

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `tooCloseToTurn` on a route of several points (queued moves, patrols, the way round an obstacle), smooth control | Sta2Classic, Fo3, FleetOps4, Fo4 | a ship at rest within `tooCloseToTurn` of the route's last point did not steer: unless the first point lay ahead of it, it stood still until the stuck-order watch ended the order | it turns to the first point and flies the route; the radius counts only on the last leg | a ship must not stand with an open order; accepted in docs/DIFFERENCES.md. The original does neither: it gives such an order up at once (measured on Roots; the same code in stock Armada II, read from the executable, static; FO3 and FO4 derived). STA64 already flies such routes under the Armada I model |

Not changed: a single goal within `tooCloseToTurn` of a ship at rest does nothing, and a class whose
turning circle is wider than `tooCloseToTurn` stands beside a goal between the two. Both as measured on
Roots, the second with an invented class; no physics file of Roots, Fleet Operations 4 or stock
Armada II is like that.
