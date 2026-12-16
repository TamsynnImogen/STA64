# PR #2145: Viewer: own fallback team colours instead of a stock copy

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Team colours when the mounted content has no team colour file | all | The viewer, lobby swatches and match seats used a built-in copy of the stock palette | They use STA64's own palette: a neutral grey and eight seat colours with evenly spaced hues, authored for readability (not measured) | Clean-room policy (ADR 0003): no content copied from game files. An install's own file is still read at run time, unchanged |
