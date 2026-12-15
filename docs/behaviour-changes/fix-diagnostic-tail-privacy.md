# PR #2072: Protect sensitive lines across diagnostic rotation and export

Evidence grade: reproduced with invented diagnostics in the Linux packaged helper and local Python relay tests.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Diagnostic clipping | Desktop, all | A credential marker could fall outside the retained log or preview tail | Omit an incomplete leading line at rotation, then redact whole lines before clipping excerpts | Prevent a partial value from appearing in ZIP or relay preview |
| Paths and credentials | Desktop and relay | Invisible characters could split markers and a single backslash path could remain | Remove invisible controls before matching and cover Windows rooted paths | Keep filtering consistent across destinations |
| Recovered session metadata | Desktop, all | Unexpected fields could carry through to diagnostics | Admit only scalar build and start metadata, then apply the selected diagnostics | Preserve explicit opt-in |
