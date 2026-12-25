# PR #2774: shield model names are read between their quotes, and a missing closing quote is named in the log

Evidence grade: read from the executables and hooks, static (Armada I, Armada II, FO 3.x, FO 4, Roots). All of them take a string between the first two quotes of the value and ignore the key when one is missing.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `ShieldHit`, `ShieldHitCritical`, `ShieldDown`, `ShieldAdd`, `ShieldSub`, `ShieldSpecial1` to `4` with a second key run into the same line | FO3, FO4, Roots | the whole rest of the line was taken as the name, no such model was found and the craft drew the default model | the name between the first two quotes, so the craft draws its own model | read from the executables and hooks |
| the same keys without any quotes (`ShieldHit = name`) | FO3, FO4, Roots | the name was taken and the model drawn | the key is ignored and the craft draws the default model, with a warning that names the file and the key | read from the executables and hooks |
| any text key without its closing quote | all but Native | ignored where the engines ignore it, but often without a word; the shield keys logged only a missing model | one warning that names the file, the line and the key. The key is ignored as before | the engines ignore it |
