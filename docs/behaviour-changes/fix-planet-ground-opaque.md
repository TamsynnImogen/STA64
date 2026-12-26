# PR #2830: a planet's ground is opaque whatever its texture's alpha holds

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| the alpha channel of `groundTextureName` | Armada II, Fleet Operations 3.x and 4, Roots; Stock look | the sky behind the planet showed through the ground where the alpha was below 1, with `STA64_groundAlphaGlow` on or off | the ground is opaque; the alpha is only read by `STA64_groundAlphaGlow` | the original draws the ground opaque and ignores its alpha (read from the executable, static); the fault was STA64's |
| the alpha channel of `atmosphereTextureName` on a planet that is a cloud shell alone (`groundDistance` below -1) | the same; both looks | the sky showed through the shell where the alpha was below 1 | the shell is opaque; clouds over a ground blend as before | STA64 already treated this shell as opaque |
| a planet that is a cloud shell alone whose texture is missing | the same; Stock look | not seen, but models behind it were hidden | not drawn at all: it hides nothing | a missing texture must not leave an invisible ball |
| the clouds of a planet with a ground whose cloud texture has a Remaster surface recipe | the same; Stock look after a switch from the Remaster look | the shell stayed opaque and overwrote the ground | the clouds blend over the ground again | the Remaster look left the shell's blend changed |
