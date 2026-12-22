# PR #2474: buildHardpoint uses the engine's class radius and model centre; no extra exit push

Evidence grade for every row: read from the executable, static (stock Armada II and Roots;
Fleet Operations 3.x and Evolution assumed to run the same routines).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `buildHardpoint` fallback distance (node absent or empty) | A2, FO3, FO4, Roots | 1.5 times the model's horizontal bounding circle | 1.5 times the class radius | the engine measures by its class radius |
| new craft's exit leg length | A2, FO3, FO4, Roots | 1.1 times the two units' collision radii (horizontal bounding circles), then moved further out along the heading until clear of the yard's collision shape | 1.1 times the two units' class radii, and the craft is let go there | the original's leg stops at the computed distance |
| default rally distance and existence | A2, FO3, FO4, Roots | 3 times the yard's collision radius | 3 times the yard's class radius | same field |
| default rally height | A2, FO3, FO4, Roots | yard's model-centre height from mesh vertices only | model-centre height including sprite nodes | the engine's sphere includes sprite nodes |
| `collisionRadius` | Roots | no effect on the build exit | a positive value is the class radius for the build exit, fallback and rally | the Roots engine's object radius |
