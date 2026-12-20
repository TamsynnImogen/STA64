# PR #2344: HUD: show only active shield sectors and orient their sprites

Evidence grade: read the mask conventions in A2FOCraftIdentity and A2FODirectionalShields. Verified with self-authored mounted sprites in a windowless GPU test. No original game comparison.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| directionalShields 2–5 | owned unit on a stock HUD with a graphic area | assumed a quad | use active slots, authored rectangles and oriented tri or hemisphere masks | retain depleted tracks without drawing inactive ones |
