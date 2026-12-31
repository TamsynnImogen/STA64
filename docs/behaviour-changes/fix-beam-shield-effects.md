# PR #0000: Shield effects at the ends of the shield beams

Read from the executables, static, in stock Armada II, Fleet Operations 3 and 4 and Roots (the hooks patch none of these
routines; two rules are Roots' own). Stock look only. Armada I is not read and stays as it was.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| shield effect of the energy-shield converter (`esconverter`) | A2, FO3, FO4, Roots | none | the add type stands on the target from the beam's start to its end, turned to the beam, in the colour of the target's shields | the ordnance makes it at launch and updates it every tick |
| shield effects of shield inversion (`shieldinv`) | A2, FO3, FO4, Roots | none | the sub type on the target and the add type on the firing ship, as above; none with `ignoreShield` or when the target's shields are at zero at launch | the same |
| end of the converter's beam | A2, FO3, FO4, Roots | on the shield shape while the shields are up and without `ignoreShield`, else on the hull | always on the shield shape; from a hardpoint inside that shape, at the target's centre | the ordnance's update clips the beam every tick and asks for neither |
| end of shield inversion's beam fired from inside the target's shield shape | A2, FO3, FO4, Roots | at the hardpoint: a beam without length | at the target's centre | the clip finds no crossing and leaves the end at the centre |
| `ignoreShield` on the converter | Roots | moved the beam's end | takes the shield effect away, the beam's end stays | Roots tests the key only where the effect is made |
| `damageBase` other than zero on shield inversion | Roots | no effect on the drawing | the effect on the target is the plain shield hit; no damage | Roots chooses the type by the damage |
