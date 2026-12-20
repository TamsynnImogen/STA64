# PR #2265: Editor: keep pressed widgets alive and ignore secondary activation

Evidence grade: Not measured on the original. Tester report, editor frame lifecycle and pointer events.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Panel mouse input | All editor profiles | left clicks lost and secondary clicks could activate | stable press targets and primary activation | dispatch a click to the original widget |
