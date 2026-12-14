# PR #1986: Recognise visible nonletter module types in Fleet Operations yards

Evidence grade: read from the executable, static. The synthetic tests exercise STA64. Original runtime behaviour was not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `module#Type`, `#TypeAllowed` | Fo3, FleetOps4, Fo4 | Discarded a slot starting with a digit or punctuation. | The first visible ASCII character identifies the type and its selection limit. | The hook reads one character, lowercases it and uses that character for the type lookup. |
| `buildItem#Code` | Fo3, FleetOps4, Fo4 | Dropped codes containing digits or punctuation, so direct orders could miss the module gate. | Sorted codes include those characters for both selection and direct admission. | The hook sorts the characters of the product code without a letter filter. |
