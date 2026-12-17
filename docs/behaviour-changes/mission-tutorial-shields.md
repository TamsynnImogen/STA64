# PR #2168: Roots mission Lua: script shield writes on helper objects, as in the original

Evidence grade for every row: read from the executable, static (the Roots MMM loader's `shields`
setter and the stock `SetShieldPercent` call). Not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `Entity.shields = x` / `SetShieldPercent` on a planet, a hidden helper object or another object of the engine's craft class that STA64 holds as a prop or resource | every profile | rejected by the sim, counted as unsupported | the object's shield pool is set to that fraction of its maximum | the loader setter is registered on the craft class and writes the pool without a hull or kind check; the stock call checks only the craft type bit |
| `EntityFinder` after `Entity.remove` on a unit added in the same update | Roots | the removed spawn is still listed, and edits on it are rejected when it lands | not listed | the original adds and removes at once; STA64 already drops a removed live unit from the finder |
