# PR #1856: Recognise hidden light markers in coverage reports

Evidence grade: STA64 source and synthetic fixture. No legacy runtime claim.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `hidden` in check_pack | All | Reported as unread | Counted as understood | The map loader already reads it for background lights. Missing map references still fail independently. |
