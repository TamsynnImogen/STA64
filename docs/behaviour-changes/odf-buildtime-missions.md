# PR #2503: buildTime for scripted-mission computer teams and the Fleet Operations recycle duration

Evidence grade: read from the executable, static (start-location levels, build time); read from the hooks, static (recycle duration).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `buildTime` of a seat on a start location that fixes a computer level (a mission's own computer teams, fixed easy, medium and hard seats) | Sta2Classic, Fo3, FleetOps4, Fo4 | such a seat built at full time (it had no handicap row); a fixed seat took its level from the lobby's AI name | it takes the level of its start location (medium, easy or hard) times the AI build-time slider, whoever controls the seat; costs stay unscaled in a mission, while in a skirmish such a seat also pays the level's cost handicap (a human seat included) | the engines set the team level from the start location kind, and the build time rule has no game-type test |
| `recycleTime` / `buildTime` share of a recycle | Fo3, FleetOps4, Fo4 | a computer seat's recycle took the full time | multiplied by the owner's slider-times-level factor (any class, owner at the start), then by the setup modifier | the hooks apply the computer handicap to the recycle duration as a build does |
