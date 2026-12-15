# Roots HUD text follows Roots' own font rule (#1825)

- [?] Roots: on-screen glyph size of the briefing text and a HUD readout at a common resolution against a frame of the original (the rule is read from the executable, static); bench checklist #1772.
- [ ] Roots: which HUD texts use the extra small role is not measured; the role exists (`StockRole::Small`) but no text asks for it yet.
- [ ] Fleet Operations 4.0 and 3.x: whether their hook applies the same font rule as Roots is not measured; they keep today's path.
- [x] Roots: the Roots font rule reaches the texts on the stock text path: the role-marked ones (the briefing and objectives panel, notices) and the stock HUD's labels (`stock_label`: the selection panel's name and class lines, the numbers beside the bars, the resource readouts). The tooltip stays on the plain box (the stock tooltip is gated on the Armada II look), and the info bar, the pause box and STA64's fallback labels keep the plain path in every profile, as for stock Armada II. (accepted: Scope description of what is covered)
- [ ] Roots: `clip_to_rect` (`ui/hud/stock/info.rs`) skips the clip of a free-text name only for the stock Armada II rule (`stock_family`); Roots' names on the stock path are still clipped to their rectangle, which the original engine does not do. Gate it on `font_rule().is_some()` with a test.
- [x] Roots: the install-gated placement check in `ui/hud/stock/gpu.rs` (`on_path`) looks at `stock_family` only, so it does not check placed stock text on a Roots install. (accepted: Test coverage gap)
