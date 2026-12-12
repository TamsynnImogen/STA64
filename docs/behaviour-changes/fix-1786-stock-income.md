# PR #1881: Resolve stock planet mining defaults

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `miningMultiplier`, `miningRate` | Sta2Classic | An absent factor or rate prevented orbital income | A planet station with a handled resource defaults to 1 and a planet node with income keys defaults to 10 per second | Stock class and resource defaults, static (#1786) |
| `trickleMiningRateFraction` | Sta2Classic | Missing fraction disabled the floor | A positive floor and positive rate default to a base yield of 2 per second before modifiers. Explicit zero remains zero. | Stock resource default, static (#1786) |
