# PR #2465: AI: fleets and strike forces carry out the strategic goals (Armada II family, planner 4)

Computer players change in four profiles: Sta2Classic, Fo3, FleetOps4 and Fo4 (Roots), on maps
with bounds. Armada I and Native keep their behaviour. Evidence grade for every row: read from
the executable, static (stock Armada II; the Fleet Operations hooks and the Roots engine for
the rows that name them).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| warship orders of a computer seat | Sta2Classic, Fo3, FleetOps4, Fo4 | attack waves of a drawn size and a home guard around the base | every carried-out goal forms a new fleet sent to its cell (attack, defend, explore and siege fleets with the engines' stages); escort goals guard their craft; no waves, no home guard | the engines' fleets carry out the strategic goals |
| fleet destination height | Sta2Classic, Fo3, FleetOps4, Fo4 | waves moved to their targets' positions | drawn between a quarter and three quarters of the map's height within the combat band, from the seat's stream, kept on the map | the engines' execution draw |
| explore order | Fo4 | (no explore fleets) | explore fleets search and destroy | the Roots engine's explore stage |
| siege and attack timing | Fo4 | (no fleets) | shorter siege rally, closer rally distance, more frequent station recheck, no attack rally wait | the Roots engine's constants |
| `fleetAIRatio` | Sta2Classic, Fo3, FleetOps4, Fo4 | read, unused | outside missions each newly finished warship draws against it once; winners join strike forces (up to a fixed size), take no goal, and are sent to the best attack goals each planning pass | the engines' craft start |
| `explorationFailurePenalty` | Sta2Classic, Fo3, FleetOps4, Fo4 | no failures were counted | a ship of an explore fleet whose move is given up counts a failure in its destination cell | the engines' explore stage |
| ships' goal kind | Sta2Classic, Fo3, FleetOps4, Fo4 | none | each ship carries the kind of the goal it was carried out for until released (for the distress answer of part 5) | the engines' execution |
| squad of a done goal | Sta2Classic, Fo3, FleetOps4, Fo4 | a done goal whose pairing held two or more committed ships panicked the controller (an index past the pairing's members) | its ships form one squad | fix to part 3 |
| ships flagged special forces in a fleet | Sta2Classic, Fo3, FleetOps4, Fo4 | (no fleets) | a ship a mission flags special forces leaves its fleet and strike force and gets no fleet orders (STA64's rule, not established in the original; interim) | missions flag ships to control them |
