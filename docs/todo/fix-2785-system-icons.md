# System icons under units (#2785)

## Needs your check

- [?] Fleet Operations 3.x and 4: switch a system of an own ship off or have one destroyed. The icon shows under the ship without hovering, darker than in Roots (read from the executables, static; only Roots is measured).
- [?] Stock Armada II: rest the pointer on a ship with a destroyed system, also with other ships of its team selected. The icons come up with the bars of each (read from the executable, static; the new looks are not measured there).

## Follow-ups

- [ ] Repair sparks (`fx/repair_sparks.rs`) take a unit whose class has no crew for a derelict and draw none on it. Find out what the originals do there; the simulation's own check asks for a crew capacity.
- [ ] The Armada II family: a destroyed system that is also switched off, a system switched off before its ship became derelict and one that a timed effect hits on a derelict blink yellow over the red, and a derelict keeps the icon of a system a script switches on again (read from the executables, static). STA64 does neither: its view marks a destroyed system as held only while a timed effect runs, and does not tell a switch or an effect from the lost crew.
- [ ] The Armada II family: whether a ship keeps its icons while it explodes is not established. STA64 keeps them until the unit is gone.
- [ ] Fleet Operations 3.x, 4 and Roots: with the pointer on the sensor or weapon icon under an own unit, the games show the unit's range rings (read from the hooks, static). STA64's icons do not react to the pointer.
- [ ] The Armada II family: an effect on a unit that belongs to a system makes that system's icon blink too (read from the executables, static). STA64 blinks for the systems that a switch or a timed effect holds off; whether an original effect does so without holding the system off is not established.
- [ ] The Armada II family reads the sprite name of the system icons from the layout key `selectSystem` and falls back to a fixed name (read from the executables, static). STA64 always uses the fixed name (`overlays/systems.rs`); read the key, then say so in the handbook's section on system icons.
