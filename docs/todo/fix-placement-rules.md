# Stations where the original allows them

## Follow-ups

- [ ] [FO Roots] Computer player: a station with `beneficialBuildForce` whose listed objects all stand too far from its bases still holds up the rows after it in the build list. Skip it as while none stands (`sta_ai`, `has_a_place`).
- [ ] Computer player: a test that its site search leaves room beside the site of a craft on its way to turn into a station (`site::reserved_by`); the placement check itself is tested in `sta_sim`.
