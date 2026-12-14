# PR #NNNN: Cloaked and building hulls fade under hull lighting

Evidence grade: read from the executable, static (the Armada I start value and step of the shared transition opacity); the hull rows restore what each profile's cloak rule already said and were not drawn (not measured).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| cloak opacity on hull-lit parts | all | hull-lit parts (the default look) stayed fully opaque while cloaking and cloaked; only blended parts and sprites faded | hull-lit parts are drawn blended at the unit's cloak opacity and keep the hull look | the hull material ignored the unit's fade |
| build fade on hull-lit parts | all | `UnitFade::build` never reached hull-lit parts | it does, multiplied with the cloak fade (nothing sets it below 1 today: partial stations are cut by geometry) | same gap |
| Refit look's cloak fade on hull-lit parts | all (Refit look) | not drawn on hull-lit parts | drawn | same gap |
| parts appearing while a unit is faded | all | a model loaded after the fade was set, a unit first seen already cloaked, or a part rebound by a capture stayed opaque until the fade changed again | faded from the frame it takes its look | the fade was applied only when its value changed |
| Armada I shared transition opacity at game start | Sta1Classic | started fully transparent, so an engage made the ship vanish and climb back | starts at the engine's start value, climbing first | the engine makes the transition material at that opacity with a positive step |
