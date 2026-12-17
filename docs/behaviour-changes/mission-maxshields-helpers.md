# PR #2169: Roots mission Lua: script max shields on helper objects, and shield writes on units with no hull, as in the original

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Script `SetMaxShields` / `maxShields` target | all | Accepted on a ship or station with hull above 0 only | Accepted on any ship, station, prop or resource (helper objects, planets); a shot is still refused | The original's max setter has the same gate as the fraction setter (craft bit, removed flag clear; executable, static) |
| Script shield writes (fraction and maximum) on a unit with no hull | all | Refused | Accepted | The original has no hull check (executable, static) |
