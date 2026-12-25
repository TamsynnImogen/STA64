# PR #2721: An attack goes on without its target while another enemy is in reach (Armada II family)

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| An attack, ordered or picked by the ship itself, whose target dies, comes to be seen as another side's (captured, allied), or loses its crew to a human's attacker | Fo4 | It ended | It goes on without a target: the ship takes the best enemy within the larger of `rangeScan` and its longest regular weapon range, closes in on it, and the attack ends when there is none. The order itself is not rewritten to the new enemy | Measured in Roots: died, captured and derelict, with sensors longer and shorter than the guns; a human's ship, and a computer's for a target that died |
| The same | Sta2Classic, Fo3, FleetOps4 | It ended | As above | Stock Armada II read from the executable, static; the Fleet Operations hooks leave the routine alone, derived |
| An attack without a target, the one above or one a script or a computer player gives, at yellow alert | Sta2Classic, Fo3, FleetOps4, Fo4 | The ship fired at the enemy it had taken | It closes in and fires only for a while after it was hit, as its other fire at yellow; an enemy that scores nothing is not taken | Measured in Roots, but for the score (read from the executable, static, as for the other three) |
| The same at green alert | Sta2Classic, Fo3, FleetOps4, Fo4 | It attacked | It ends at once | Measured in Roots for an attack whose target is gone; the rest read from the executable, static |
| The same attack on a ship with a queued move | Sta2Classic, Fo3, FleetOps4, Fo4 | It flew on | Unchanged | STA64's choice, not measured |
| Armada I, Native | Sta1Classic, Native | It ended | Unchanged | Armada I not compared; Native ours, not chosen |
