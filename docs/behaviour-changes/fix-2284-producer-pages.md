# PR #2324: Production: resolve submenu children for ordinary shipyards and starbases

Evidence grade: read from A2FOHybridBuild's published producer submenu rules and checked against synthetic inherited ODFs. No original-engine measurement.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| buildItemXRefitY | A2, FO3, FleetOps4, Roots | the page label occupied a product slot | publish children in numeric order for shipyards and starbases | admit real products with their own costs |
| no resolved products on a page | same profiles | an empty list could allow any product | retain a restriction even for an empty roster | a broken submenu must not grant arbitrary orders |
