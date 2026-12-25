# PR #2729: A ship whose goal is moved off parked ships no longer stands there for minutes

Evidence grade: not measured (STA64's own rule).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Stuck-order watch: a goal moved off a stopped object | Armada II, Fleet Operations, Roots | Each move of the goal counted as a new order, so the clock started again. A ship between parked ones that handed the goal to and fro could stand under its order for minutes | The order stays the same one and its clock runs on: the route is planned again after 20 s without headway, and the order ends 40 s later. Ships that stood for minutes without a chance now stop trying | A ship that cannot reach its goal must not stand under an order that never ends |
