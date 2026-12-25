# PR #2763: Ordnance that harms only the shields (damageMode 2)

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `damageMode = 2` on `unitorpedo` and `unibeam` ordnance | FO3, FO4, Roots | ignored: what bled through the shields or was more than they held hurt hull, systems and crew | only the shields take damage, the rest is lost; the hull shows no spark | read from the hooks and the executable, static |
| Shield hit of a torpedo that does no damage to raised shields | A2, FO3, FO4, Roots | drawn only for `damageMode = 1` | drawn for every torpedo without `ignoreShield` that meets raised shields | read from the executable and the hooks, static: the missile routine asks for the shields and the contact, not for the damage |
