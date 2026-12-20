# PR #2237: Audio: in-game button sounds come from the race ODF

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| race ODF `clickSound` | Sta2Classic, Fo3, FleetOps4, Fo4, Native | Not read; in-game buttons clicked with the config header's `cfgSOUND_BUTTON_SAMPLE` | At match start the local player's race sets the in-game button press sound; absent, the race's `name` plus a fixed click suffix (executable, static) | The original reads the key in every Armada II family engine; the header sample is only the sound settings dialog's |
| race ODF `rolloverSound` | Sta2Classic, Fo3, FleetOps4, Fo4, Native | Not read; in-game rollover was one fixed file for every race | At match start the local player's race sets the rollover sound; absent, the race's `name` plus a fixed rollover suffix (executable, static) | As above |
| missing in-game button sound file | Sta2Classic, Fo3, FleetOps4, Fo4, Native | Replaced by the menu button sounds | Logged once at match start, replaced by the engine's own in-game button sound, silent when that is missing too (executable, static) | The original's fallback chain |
| sound mount under Roots | Fo4 | Sound did not see a mod's copy in the Roots settings folder (the content did) | Every sound (effects, voices, music, the sound event table) resolves through the content's layers; a mod's settings-folder copy now also wins over its parent mods and the base game | A mod's own sounds there were not found |
