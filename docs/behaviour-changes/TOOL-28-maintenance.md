# PR #1992: [TOOL-28] Desktop maintenance and reporting

Evidence grade: measured with synthetic Linux children, a local browser and packaging fixtures. In-game layouts and Windows runtime behaviour are not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Packaged interactive desktop launch | All six on Linux and Windows | Engine runs alone and records local diagnostics | Sibling supervisor monitors a session and offers feedback according to the persistent preference | Keep the reporter usable after renderer and engine failure |
| Main, pause, settings and mod menus | All six with the desktop helper | Local diagnostics under Esc | Add report and maintenance controls including a version indicator | Preview selected data and manage updates without a renderer dependency in the helper |
| Release packaging | Linux and Windows | Single game executable | Include the maintenance executable and build a separate full update payload for offline signing | Keep the original installation available for recovery |
