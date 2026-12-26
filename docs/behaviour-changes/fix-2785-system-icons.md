# PR #2839: Icons of failed systems under units, by the games' own rules

Evidence grade: measured in Roots; read from the executables, static, for Fleet Operations 3.x and 4 and stock Armada II, unless a row says otherwise. Armada I has no such icons.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| system icons under a unit | FO 3.x, FO 4, Roots | none | under every unit of the local player, hovered or selected or not; none for other teams | measured; 3.x and 4 static |
| ships that show the row | A2 | the hovered one | every ship that shows its bars: the hovered one, and with it the selected ones of its team | static |
| which systems have an icon | A2 | all the class has | those that do not work: destroyed until wholly repaired, switched off, or disabled for a time; on a derelict all | static; measured in Roots, but for the derelict |
| order of the icons | A2 | engines, weapons, shields, life support, sensors, each with the picture of another system | shields, engines, life support, sensors, weapons, each with its own picture | static; measured in Roots |
| look of an icon | A2 | dark when off, yellow when damaged, white when whole | grey; red for what is still to be repaired; blinking yellow while held off | static; measured in Roots |
| place of the row | A2 | centred, further below the unit | a little right of the centre, nearer to the unit | static; the spacing measured |
| `systemIconCriticalColor`, `systemIconDisabledColor` | Roots | HUD readouts only | also the red and the yellow of these icons | static |
