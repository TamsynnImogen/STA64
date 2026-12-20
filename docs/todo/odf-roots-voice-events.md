# Unit voice events per game (PR #NNNN)

## Needs your check

- [?] `constructionVoice` (#1772): in stock Armada II and Roots, cancel a running research at a research station: one line or two (its research-cancelled line, then the construction-cancelled line)? STA64 says none yet (#2318).

## Follow-ups

- [ ] `eventAcknowledge`: Shift with a lit special button sets the original's activate flag (the attack line when `attackSpeech` is on, and the toggle stays on); STA64's special button has no Shift variant. (fix: Armada II, Fleet Operations 3.x and 4, Roots: a Shift press of a lit special button gives a special order with the activate flag set; it does not switch a running toggle off (a weapon that needs a target is re-fired instead) and says the attack line when `attackSpeech` is on. Read from the executable, static)
