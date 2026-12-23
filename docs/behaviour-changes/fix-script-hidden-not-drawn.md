# PR #2543: units a mission script hides are not drawn

Evidence grade: read from the executable, static (the original keeps one hidden flag per
object, set from the class key and by the script call alike, and its object draw skips a
flagged object whole).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a unit a mission script hides (`Entity.hide = true`, the Armada II hide call) | all | still drawn, clickable and boxable | not drawn: no model, health bar or hover frame, cannot be clicked or boxed, as for a class with `hidden`; drawn again once the script shows it | the original skips the whole draw of a hidden object; the handbook says `hide` stops drawing |
