# PR #1847: Ignore unused build availability parents

Evidence grade: read from the Fo3 hook, static (#1836). Original runtime not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `buildItem#AvailabilityParent` | Fo3, Native | An invalid parent hid a button even when the availability mask tested nothing. | A nonzero mask containing only unknown bits shows the button without a warning. | Only a visibility link or a recognised test reads the parent. |
