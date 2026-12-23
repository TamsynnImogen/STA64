# buildTime: scripted-mission computer teams and the FO recycle duration

- [ ] A mission launch takes the AI build-time slider from the player's own single-player setting (default 100, which is the match option's default); STA64 has no such setting, so a mission always runs at the default. Add it when the single-player game-settings dialog exists.
- [ ] The human lobby slot's level number was not read; a human seat takes no handicap here (a human seat taking one would show in every skirmish).
- [ ] A skirmish map whose start location fixes a level now overrides the lobby seat's AI level; whether the lobby offers such fixed seats at all is a separate question (the level is the map's, as in the original).
- [x] Review (#2503), low: `sta_content::start_kind_level` trims and lower-cases the start-location kind; whether the engines compare it case by case was not read (the same open point as the exempt build-time name). Read since: the Armada II family compares it exactly, case by case and untrimmed; STA64 now does too there (odf/buildtime-tooltip).
- [ ] Review (#2503), low: `docs/handbook/src/content/docs/maps/bzn.mdx` (since #1652) lists the start-location kind strings verbatim; under ADR 0003 lookup names belong in code only. Reword it to describe the kinds without their strings, or record a ruling that map-format kind strings a modder must write may be named in the handbook.
