# PR #2478: ODF: a toggled-off hologram runs out as in the original

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `toggle` on a hologram generator, switched off by a repeated order | Sta2Classic, Fo3, FleetOps4, Fo4 | The impersonation (model and perceived owner) ended on the tick of the order | It ends after a short run-out, as in the original, with no fade; an order to project again within that time replaces it without a gap (executable, static; run-out length inferred) | The weapon keeps topping the projection up while on; after switch-off the remaining time runs out |
