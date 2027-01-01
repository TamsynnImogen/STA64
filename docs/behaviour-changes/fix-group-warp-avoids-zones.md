# PR #0000: groups on a warp move go round a planet's no-warp zone together

Evidence grade: not measured. The originals' followers hold a place beside their leader and only the leader plans (read
from the executable, static), from which the old behaviour is inferred; how the originals' followers leave warp on the
way was not read.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a follower's place in a formation move at warp, beside a planet's zone (`cfgPLANET_DEWARP_RADIUS_MULTIPLIER`, `cfg_WARP_INHIBITION_BUFFER`, `cfg_WARP_INHIBITION_COST`) | Armada II, Fleet Operations 3.x and 4, Roots (content with such zones) | steered at its place beside the leader's aim point, through the zone; dropped out of warp there and crossed at impulse | a place on the way inside a zone the leader's aim point is clear of is the aim point instead, and a leg to its place that crosses a zone is planned round it at warp; places at the destination stay | the group stays together |
| a follower's shifted route in a group move at warp | same | a shifted point inside a zone was flown to, at impulse inside | such a point on the way is left out, and the follower plans round the zone at warp | the group stays together |
| the size of the zone for planning | same | grown by the buffer or the planning ship's own class radius | in a group, by the class radius of its largest member for every member; a goal inside that larger zone only is still flown to round the zone of the ship's own size | a wide ship on a small leader's track was stopped by the zone |
| end of warp of a formation follower while its leader flies round something | same | left warp when near its place beside the leader's next aim point | leaves warp no earlier than its leader would | followers dropped out of warp on every bend of the leader's way |
| end of warp of a follower in a group move | same | left warp before every point of its shifted route | leaves warp once, before its place at the destination | the leader flies its points at warp; followers fell behind at each |
| a follower still on its way when a formation on a warp move has arrived and dissolves | all with formation moves | kept the point it was steering at beside the leader's way, and stopped there, short of the goal | flies on to its own place at the destination, as on a plain move | a warp move was taken for a job of its own |
