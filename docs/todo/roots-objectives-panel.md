# Briefing and objectives panel from the sheets' own art (PR #1827)

## Needs your check

- [?] Briefing and objectives panel, classic looks: compare with the original in Roots and Fleet Operations 4.0 at 16:9, 16:10 and 4:3 windows (position, the right-edge overhang on the narrower sheets, translucency), with a long briefing text (clipped, overflowing or over the OK button) and the OK button's hover look; bench checklist #1772.
- [?] Briefing and objectives panel, stock Armada II and Fleet Operations 3.x: the objective list's columns, spacing and the completed colour against a frame of the original; bench checklist #1772.

## Follow-ups

- [x] Briefing and objectives panel: Roots' own font rule (#1825) sets the briefing body and the objective lines' size there (done in the Roots font rule PR).
- [ ] Briefing and objectives panel: art past the sheet's canvas is cut at the canvas's edge (interim until a frame of the original shows what it does). On Roots' and Fleet Operations 4.0's 4:3 and 5:4 sheets this also cuts the right end of every briefing and objective line and most of the OK button, its label included (Enter still closes the panel); if the original shows the whole panel there, fit the group to the canvas instead.
- [ ] Briefing and objectives panel: text longer than its rectangle is clipped at the OK button's top (STA64's interim rule). The original wraps and places the text in its rectangle but never clips it (Armada II family, read from the executable, static; Armada I not read): stop clipping.
- [ ] Briefing and objectives panel: in single player the original pauses the game while the panel shows (all Armada II family profiles).
- [ ] Briefing and objectives panel: Armada I's list, colours, headings, fonts and the marks of open and done lines are not compared with the original yet (it keeps STA64's rules).
- [ ] Briefing and objectives panel: a thin dark line shows at some piece boundaries in every Armada II family look (seen in STA64 frames before this change too); whether it is in the sprites themselves or STA64's sampling at the crop's edge is not checked.
