# PR #NNNN: command hotkey table labels take their keys from the install's input map

Evidence grade: read from the executable, static (stock Armada II reader; the Fleet Operations builds and Roots run it unchanged). Armada I reads no command hotkey table and is unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `commandHotkeys` label keys | A2, FO3, FO4, Roots | a label standing for one of STA64's order keys took STA64's fixed key (with per-profile exceptions written into STA64); every other label was skipped | every label takes the keys of the input map control of that name, case ignored; STA64's own key only where the player rebound it, or when the install has no input map | the original looks each label up among the input map's controls |
| `commandHotkeys` label missing from the input map | A2, FO3, FO4, Roots | a label standing for an STA64 order key still gave that key | never pressed | the original gives such a label a control that is never pressed |
| modifiers of a table key | A2, FO3, FO4, Roots | STA64's own modifier rules for its order keys | the control's `+` and `-` lines: listed keys down, excluded keys up; pressed on the frame that becomes true | the original tests the chord and fires new controls on the press only |
