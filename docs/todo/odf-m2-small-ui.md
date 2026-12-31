# Sweep slice M2, small UI and voice keys (#2001)

## Follow-ups

- [ ] `insufficientOfficersEvent`: Armada I's fixed officer shortage line is not played: the order of the tests at its build start is not read.
- [ ] `keymapLabel`, Armada I: read `keymapLabel` into the unit definition, bind the build hotkey actions from the install's `Input.map` (each action's label is its own action name, kept as code constants), and on a press queue the first build-list class whose `keymapLabel` matches exactly, when its build button is enabled. (fix: The table is settled: every Armada I build hotkey action carries, as its fixed label, exactly its own `Input.map` action name. On a press, the selected builder (not busy) searches its build list for the first class whose `keymapLabel` equals that name (exact, case-sensitive) and queues it if that class's build button is present and enabled. STA64 does not read `Input.map` or `keymapLabel`; read from the executable, static) (build-ready: A1: as stated (executable, static). A2, FO 3.x, FO 4, Roots: key not read (executable, static))
