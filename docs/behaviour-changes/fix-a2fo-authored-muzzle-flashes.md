# PR #1894: Draw A2FOExtensions muzzle flashes at firing nodes

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Weapon muzzleFlashSprite, muzzleFlashSize, muzzleFlashDuration and muzzleFlashColor | Armada II family with A2FOMuzzleFlashes selected | Only stock ordnance flares | A valid sprite flashes at the firing node, using the configured size, game-time duration and RGB. Invalid or missing art skips the flash. | Extension module contract, static review and synthetic fixtures (#1155) |
