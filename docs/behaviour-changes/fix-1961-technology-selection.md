# PR #2445: Restore the Evolution tech choices and resolve the selected tree by format

The original Advanced menus were checked on Evolution and Roots. File selection was measured on a later host with both content versions. Original match admission on the earlier host is still open.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Technology level | Evolution | Only the initial slot was selectable | Both layouts and the host lobby offer all six slots and restore the choice | Both original menus show the slots even when several lead to the default tree |
| `techFile#` | Evolution, Roots | The first indexed list always won | The fixed lookup checks directories in priority order and keeps the child first in the same directory. The feature pack keeps its recursive mod priority | Cross-directory and same-path overrides measured separately. The extension uses its own index |
| `TECHTREE_DEFAULT_FILE` | Evolution, Roots | A terminated quoted definition left punctuation in the requested path | Missing or empty entries use the configured filename without its statement terminator | Original default selection and guide p. 113 |
| Named tree | Evolution, Roots | Stem matching could retain or substitute a different format | Match and map overrides select the specified TT or XML file. An unavailable replacement warns and keeps the current rules | Paired file selections and guide pp. 83–84, 367. The retention policy still needs in-game comparison |
