# PR #2791: a planet's city lights, clouds and halo are always drawn in that order

The halo is STA64's own; the original games have none. The city lights behind the clouds are the original's rule.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| draw order of a planet's cloud shell and halo | all, where the halo is drawn (not in the Stock look) | not fixed: both share the planet's centre, so entity numbers decided | the halo after the clouds, so the rim of the main menu's planet is slightly brighter | the picture must not depend on entity numbers |
| draw order of a planet's city lights and clouds | all, where cities are drawn (not Armada I) | on a planet with a radius above about 8, the half of the lights facing the camera was drawn over the clouds | the lights are behind the clouds, from every side and at every size | the original draws the clouds after the lights; the half sphere's own centre decided the sort |
