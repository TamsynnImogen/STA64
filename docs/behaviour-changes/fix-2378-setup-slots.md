# PR #2435: Respect the first declared faction in a shared Instant Action slot

The measured cases cover stock Armada II, Fleet Operations 3.2.7, an independent 4.0.0.0 hook with 40000 content and the Roots launcher with both 40000 and 50000 content.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `instantActionSlot` | A2, FO3, FO4, Roots | All the IDs sharing a slot entered the list in stem order, including late map aliases | The first declaration gets the slot on both seats and in Random. A different slot may reuse a caption | Reversing the declarations changed which faction the original offered |
| Assault seat with a locked ID | Same | The selector could show Random if the ID was absent from the picker | The seat displays its authored faction. An explicitly locked slotted alias still launches and survives preset loading | A map reference uses its own ID even when another faction occupies its menu slot |
