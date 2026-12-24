# Fleet Operations 4: team colours off by default, with the Team Colors option (PR #2635)

## Needs your check

- [?] Fleet Operations 4, Options → Graphics → Team Colors: unticked by default, ships and stations show no team colour; ticking the box colours them at once, and the choice is still there after a restart and holds in Roots too.

## Accepted

- A `settings.cfg` edited by hand to hold both `team_colors` and the old `roots_team_colors` follows whichever line comes last. STA64 itself writes only the new name.
