# Roots HUD text follows Roots' own font rule (#1825)

- [?] Roots: on-screen glyph size of the briefing text and a HUD readout at a common resolution against a frame of the original (the rule is read from the executable, static); bench checklist #1772.
- [ ] Roots: which HUD texts use the extra small role is not measured; the role exists (`StockRole::Small`) but no text asks for it yet.
- [ ] Fleet Operations 4.0 and 3.x: whether their hook applies the same font rule as Roots is not measured; they keep today's path.
- [ ] Roots: the Roots font rule applies to the texts that carry a stock role mark (the briefing and objectives panel, notices); other Roots HUD texts keep the plain path until they are wired to the role rule, as for stock Armada II.
