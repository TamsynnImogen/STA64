# Billboards keep their size, missing pictures, tiled beams, bars over ships, rank marks

## Follow-ups

- [?] [A2 Roots] Rank marks play their animation at the table's own length on the sprites' clock. Whether the running original steps at that pace is not settled (with the interface-picture series of `fix-interface-pictures.md`).
- [ ] [A2 FO3 FO4 Roots] A camera-facing sprite on a glTF or other non-SOD model still takes the size of the nodes above it; decide whether a replacement of a stock model should keep the sprite's size as the stock model does (`render/model_scene.rs`, `sprites::OwnSize`).
- [x] [A2 FO3 FO4 Roots] Special weapon bubbles and the models for lost shields draw nothing when their picture is missing; the originals' draw binds none and shows the colour (`render/fx/stock_bubbles.rs`, `render/fx/stock_shields_down.rs`). (done in fix/assets-roots-rest, with the parts of a shield hit's model)
- [x] [A1] A shockwave ring and a star whose picture is missing draw nothing; Armada I's two draws were not followed (`render/textures/rules.rs`). (done in fix/assets-leftovers)
- [x] [FO3 FO4 Roots] Run the original with a transporter sprite whose picture is missing: a plain square, or nothing? STA64 draws nothing (`textures::rules::plain_transport_glow`). (Roots: measured, a plain white square; Fleet Operations 3 and 4 not, see fix-asset-bench-rules.md) (done in fix/asset-bench-rules)
- [ ] [A1] How a camera-facing sprite on a sized model node or an unevenly scaled unit is sized was not read.
