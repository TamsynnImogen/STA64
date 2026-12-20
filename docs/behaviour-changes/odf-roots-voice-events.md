# PR #NNNN: ODF: unit voice events per game

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `eventAcknowledge`: special-weapon order with no target while the special is on | Sta2Classic, Fo3, FleetOps4, Fo4 | Said the attack line when the weapon's `attackSpeech` is on, unless the speaker's own point defence was on | Says `eventAcknowledge` whenever any ordered own unit has that special on (a toggle, a running beam or projection, an aura, boost or regeneration, a switched resource weapon, a weapon that starts toggled on) (executable, static) | The original's order activate flag is clear for a press of a lit or partly lit special button |
| `eventAcknowledge`: special-weapon order at a target while the special runs | Sta2Classic, Fo3, FleetOps4, Fo4 | Said `eventAcknowledge` when the speaker's point defence was on | Says the line `attackSpeech` picks (executable, static) | A target click sets the activate flag |
