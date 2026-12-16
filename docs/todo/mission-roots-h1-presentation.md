# Roots mission API batch H1: follow-ups (part of #2028)

- [ ] Nebula spin weights reach no drawn nebula: the Roots nebulae are map regions without script handles, so `Presentation::NebulaSpin` is noted as unhandled on the client. Draw the spin on the nebula's tumble axes once region-backed handles exist (`render/stock/nebula_light.rs`). (#2028, H1)
- [?] `UI:addMessage` and `UI.teamText` positions are read as pixels of the 1024 by 768 canvas the titles use; whether the original scales them with the resolution is not read (interim). (#2028, H1)
- [ ] `UI:addMessage` justification: the "by line" bit is drawn as the plain form (interim). (#2028, H1)
- [ ] `Map:loadStarfield(model, odf)` with an ODF loads the named background but does not read the ODF (interim, `map/sky.rs`). (#2028, H1)
- [?] `player.color` before a script writes one answers white: the seat's lobby colour is an entry of each client's own palette, which lockstep mission Lua cannot read (interim). (#2028, H1)
- [?] `entity.scale` before a script writes one answers (1, 1, 1); the original's starting value is not read (interim). (#2028, H1)
- [?] A seat colour a script wrote is drawn from the palette entry of that seat; an Armada I map's own team table still wins where it applies. No Armada I mission writes one; not measured. (#2028, H1)
