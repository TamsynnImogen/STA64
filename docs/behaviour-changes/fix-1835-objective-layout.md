# PR #1850: Stable spacing and marks in briefing redraws

Evidence grade: STA64 regression tests and prior layout behaviour (#1835). No claim about original rendering on a modified game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Objective spacing | Armada II and Fleet Operations classic looks | Rebuilding the list lost its spacing for a frame. | Retain the last logical line height until a new measurement is valid. | Continuous redraws can otherwise leave the list unspaced. |
| Separate title rectangle | Armada I classic look | Generic bullets replaced the mark column. | Restore separate status and text columns. | Keep established mod layout and wrapping. |
