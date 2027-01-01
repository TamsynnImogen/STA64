# PR #3024: Interface pictures whose material ignores the alpha are drawn solid

Evidence grade: `default` in Armada II seen in the original game; the rest read from the executables, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `@tmaterial=default`, or none, on a button | Sta2Classic, Fo3, FleetOps4, Fo4 | blended by the picture's alpha; a picture with an alpha of zero was invisible | solid; an `@skip` colour stays clear | the material neither blends nor tests the alpha |
| the same on a button, Armada I content under another HUD | Sta1Classic | blended by the picture's alpha | solid, as under the Armada I HUD | the rule belongs to the game's content, not to the HUD |
| the same on a panel picture, an atlas crop, a filled picture or a recharging button | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | blended by the picture's alpha | solid | every interface draw uses the sprite's own material |
| the picture beside a loading screen's tip, from the shared sprite tables, under `default` or none | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | blended by the picture's alpha | solid; a mod's tip picture that relied on its alpha shows its whole rectangle | it is drawn as interface art too |
| `@tmaterial=opaque` on interface art | Sta2Classic, Fo3, FleetOps4, Fo4 | blended by the picture's alpha | solid | as `default` |
| the Armada I HUD on STA64's own content | Native | buttons under `default` were solid | the picture's alpha counts, as under the other HUDs | the rule belongs to the game's content, not to the HUD |
