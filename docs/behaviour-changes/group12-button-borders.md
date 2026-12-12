# PR #0000: Button borders and their ODF tints per game

Evidence grades: the border colour reader, the tint rule by state and which buttons have a border picture, read from
the executable, static (Armada I, stock Armada II; the Fleet Operations engines run the same routine); which border
names the installs' interface configs set, read from data. Not measured on the bench yet (#1772). INTERIM: a border
colour the install's shared button ODF leaves out draws nothing (the original uses a zero default).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `colorBorderNormal`, `colorBorderMouseOver`, `colorBorderDisabled` | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | not read; no button drew a border picture | read once from the shared button ODF; a button with a border picture draws it over its face and under its label, tinted disabled / mouse-over (pressed too) / normal | the engines' button routine draws the border sprite with these colours |
| Armada I control buttons | Sta1Classic | the face only | every command button draws the engine's standard border, a build item the build border (a research pod the research border), a special weapon's button the border its `buttonBorder` names; the install's sprite table defines these | the engine chooses the border per button kind |
| `buttonBorder` | Sta1Classic | not read | 0 none, 1 offensive border, 2 defensive border (absent: none, INTERIM) | read by the Armada I weapon class and used for its button |
| `pauseGameUnpauseBorderImage`, `objectivesOkayBorderImage` | Sta2Classic, Fo3, FleetOps4, Fo4 | the cfg's border picture was not drawn | drawn over the button with the border colours; installs whose button ODF lacks the colours draw nothing (INTERIM, as before) | the pause box and objectives display set it as the button's border sprite |
| button panel `<name>Border` (`menuBorder` …) | Sta2Classic, Fo3, FleetOps4, Fo4 | none | the cfg's border picture, else the engine's standard one; the stock data defines neither, so nothing changes on screen there | the button panel gives each button a border sprite from its cfg key |
