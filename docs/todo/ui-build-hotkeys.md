# Build keys from the install's input map

## Needs your check

- [?] Roots: select a shipyard, leave the build page closed and press the key the input map gives one of its ships: one is queued. Select two yards of one class: each queues one. Select a construction ship and press a station's key: the placement starts.
- [?] Roots: hover a special-weapon button: its text ends with the key, and after a while the description follows on the next line.

## Follow-ups

- [ ] Bench, all of it read from the executables and hooks only: a build key with the page closed; a key shared by a command and an item (both act); a Roots selection of two yard classes. The Fleet Operations 3.x refusal of an item that its yard's allied repair upgrade names is partly inferred.
- [ ] Roots: besides a research station, one more kind of first unit keeps the key from asking the other selected class; which classes carry that flag is not read.
- [ ] A build key also closes an open formation or order menu in the original (static); STA64 closes the build menu only, and only for a construction ship or an evolving craft.
- [ ] `hotkeyLabel`: a label the string table lacks is left out of the tooltip; the original shows the raw label or its "untranslated" word, by a flag of the table (static).
- [ ] A special-weapon button's long tooltip in the original also lists the technology the weapon still needs (static); STA64 does not.
- [ ] STA64's camera, group and strategic-icon keys do not give way to an item on the same key.
- [ ] STA64's own HUD look reads no input map, so its build keys come from `hotkeyLabel` and work on the build page only.
