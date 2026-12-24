# PR #2662: one cloak gate for every special, reflector and point defence count as in use

Evidence grade: read from the executables and the hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| reflect weapon, point defence and the other specials Armada I also has, ordered while the ship's cloak engages or disengages | Sta2Classic, FO3, FO4, Roots | refused | taken as usual | one trigger test serves every special; the cloak's own hold does not count |
| the same specials from a full cloak | Sta2Classic, FO3, FO4, Roots | always refused; in Roots a ship of the fire-from-cloak class was let through | taken with `cloakEnable`, inside a cloak enhancer's range, or under a Fleet Operations cloak that leaves the weapons on | as above |
| the same specials as the computer's own choice | Sta2Classic, FO3, FO4, Roots | `cloakEnable` not asked | wanted in every cloak state, enhancer or not | the computer asks a second, stricter test |
| a running reflector when a cloak engages that holds the weapons (every stock device; the Fleet Operations cloak with `disableWeapons` on) | Sta2Classic, FO3, FO4, Roots | went off through the cloak's weapon hold, and could not run under it | goes off once at the engage, inside a cloak enhancer's range too; switched on again it stays on. Under a Fleet Operations cloak that leaves the weapons on it stays on, as before | the engage switches off every toggled weapon but the cloak; the reflector itself does not test the ship's weapons |
| computer players switching point defence on when attacked | Sta2Classic, FO3, FO4, Roots | never while the cloak held the weapons, `cloakEnable` or not; otherwise whatever else ran | only a `cloakEnable` one while the ship has a cloak running, and not while another special is in use | the same two tests |
| energy to switch on the stock point defence class | Sta2Classic, FO3, FO4, Roots | one tick's share of `specialEnergyCost` | the full `specialEnergyCost` | the weapon asks for the full cost |
| a special in use | Sta2Classic, FO3, FO4, Roots | a running reflector or point defence did not count | both keep the computer from choosing another special for that ship; a point defence counts with `special` set | they set the same switch every other running special sets |

Armada I and Native are unchanged.
