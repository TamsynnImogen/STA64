# Logo, label, hero, hotkey and preferred-select keys per game

- [ ] `label`: the Armada II family's wormhole pairing takes the labelled gates as the ones the map made; a script-made gate whose class sets `label` now carries a label too and would count. No shipped gate class sets one. Pair by map origin instead of by label. (fix: STA64's own proxy; the original pairs map gates (executable, static, prior))
- [ ] `isHero`, Armada I: whether its mouseover strip follows the same hero rule is not measured (Armada I paused).
- [x] `commandHotkeys`: the input map reader is in (odf/command-hotkeys); every Roots pair takes its keys from the map. Leftovers in docs/todo/odf-command-hotkeys.md.
- [ ] Computer players: when the Borg bore, computer override and commando specials get a computer-player score, a hero target scores zero; and when computer players get self-destruct, they never use it on a hero of their own (#2050).
- [ ] `label`: an Armada II upgrade replacement and the product that replaces its builder in the production step now take their class label in the sim, while the mission label table moves the old object's label to them: the sim's and the mission's label of that object can differ. No script reads the sim's copy, so there is no script effect; make the two agree when the mission table is fed from the sim.
