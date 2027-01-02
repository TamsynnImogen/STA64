# Roots HUD text follows Roots' own font rule (#1825)

- [x] Roots: the Roots font rule reaches the texts on the stock text path: the role-marked ones (the briefing and objectives panel, notices) and the stock HUD's labels (`stock_label`: the selection panel's name and class lines, the numbers beside the bars, the resource readouts). The tooltip stays on the plain box (the stock tooltip is gated on the Armada II look), and the info bar, the pause box and STA64's fallback labels keep the plain path in every profile, as for stock Armada II. (accepted: Scope description of what is covered)
- [x] Roots: the install-gated placement check in `ui/hud/stock/gpu.rs` (`on_path`) looks at `stock_family` only, so it does not check placed stock text on a Roots install. (accepted: Test coverage gap)
