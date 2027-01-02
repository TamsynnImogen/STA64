# Weapon, warp and repair effects by the originals' rules

- [ ] Armada I, not read: whether a shot shows by its target's sight too, whether a beam model without a named material is added to the scene, which clock its sprite animations run on, what `BEAM_MISS_LIFETIME` defaults to, and whether its micro-organism drain draws `particleArt`. STA64 keeps its earlier drawing for each.
- [ ] The model a drain or a psionic disruption draws on its target takes the scale effects the target is drawn at (`render/fx/held_models.rs`, INTERIM); not read whether the original's does.
- [ ] Sprites and particles named `default`: the originals do not cut a DXT1 or DXT5 picture (its clear part is drawn black; measured, Roots) and cut only pictures whose format has an alpha; STA64 cuts every picture at half alpha (`sta_assets` `spr_anim.rs`). Armada I draws `opaque` and unknown names without their picture, in the plain material colour; STA64 draws the picture solid.
- [?] A mod's sprite with `@tmaterial=default` and a 32-bit picture, on a model: its clear part is cut out, no square. With `opaque`: a full square, as in the original.
- [?] Armada II or Roots: a mining beam whose model names no material, seen in front of a bright background, is opaque.
- [?] FO4 and Roots: a ship entering and leaving warp stretches as in stock Armada II, its selection bubble and shield hits with it.
- [?] Armada II or Roots: blinking lights and scrolling sprites on ships stand still in a pause.
- [?] Every game but Native: a damaged system sparks only while the crew, a yard or a repair ship mends it.
- [?] Armada II or Roots: a shot from a shooter in the fog at a ship in sight is drawn for its whole way.
- [?] Armada II: a ship hit by a micro-organism drain and one under a psionic disruption carry the ordnance's model until the effect ends.
