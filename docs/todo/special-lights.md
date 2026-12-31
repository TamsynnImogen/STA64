# Lights of special weapons, and lights that hold still when the camera moves (PR #0000)

## Needs your check

- [?] Special ordnance lights (Stock look): in stock Armada II, on a high graphics detail, fire a psionic disruption, a repulsion wave and a nebula creator next to other ships and compare which hulls light up, from where and for how long.
- [?] Wave lights: in stock Armada II, a craft under its own speed boost, one held by a psionic insanity and one whose cloak an ally enhances; compare the band's direction, width, pace and colour. Pause the game: the band runs on.
- [?] A battle with many lit shots: no hull light switches when the camera pans, and the frame time holds.

## Follow-ups

- [ ] Ordnance lights by graphics detail (`odf-roots-nebula-render.md`): stock Armada II shows ordnance lights only above the middle detail level, STA64 always. Recommendation: accept it as a difference (a row in `docs/DIFFERENCES.md`), since the detail setting's default would switch the lights off for everybody. Needs a decider.
- [ ] A gravity mine under the Fleet Operations games and Roots has no row in the view, so it has neither a model nor its `lightColor` light there; stock Armada I and II draw and light it.
- [ ] A point-defence shot without a stock drawing (Armada I, Native) shows only its muzzle flash and carries no `lightColor` light.
- [ ] The nebula creator's light stands at the cloud's centre; the original's ordnance may keep the firing hardpoint's place (INTERIM). The repulsion wave's light for its `lifeSpan` is read for the Armada II family and taken for Armada I (INTERIM).
- [ ] Armada I: whether a nebula out of sight still lights hulls is not read; it takes the Armada II family's rule.
- [ ] A nebula that has no model (a gas volume only) hangs under no sight gate, so its light does not go out when it is out of sight.
