# PR #2412: ODF: special-weapon ordnance draws its sprite as the original

Evidence grade: read from the executable, static (stock Armada II; the same code in FO 3.x, FO 4 and Roots, whose hooks patch none of it); not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `Sprite` of special-weapon ordnance (Stock look) | Armada II, FO 3, FO 4, Roots | The Remaster look's recipe beam or bolt, with its own flash and impact glow | A ribbon, streak or sprite of the ordnance's `Sprite` with the class's own timeline, ends and colour, no extra flash or glow | The original draws these classes from their sprite |
| Point-defence beam (Stock look) | Armada II, FO 3, FO 4, Roots | No beam; STA64's muzzle flash | A ribbon of its sprite for `lifeSpan` to the shot it stopped; no flash | The original draws it so |
| Borg bore, technology assimilation, resource extraction and shield disruptor beams (Stock look) | Armada II, FO 3, FO 4, Roots | The recipe cone or beam | The ordnance's `shotGeometry` model, scaled by `radiusScale` and `lengthScale`, while the special runs | The original draws them as model beams |
