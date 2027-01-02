# PR #3046: Roots draws the campaign cards

Evidence grade: rectangles and rules are Armada II's (read from the executable,
static); the 1200x900 sizes are read from data; that Roots
shows this screen is seen on the bench (its card layer is not: the movies did
not play there).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| campaign card pictures on Single Player and behind the mission list | Roots | none drawn: only what the backdrop paints | each card's idle movie, gray picture for a locked third or fourth, glow movie and symbol under the pointer | a Roots mod may leave cards off its backdrop and ship them as files |
| place of a card's pointer area with more than four campaigns | Roots | every campaign in a stack of wide rows across the middle | the first four on their cards, the others in the centre panel | the rows did not match the pictures |
| where a card takes the pointer | Roots | rectangles arranged over the painted tiles | the game's card rectangles (Armada II's, one and a half times), which reach a little under the footer buttons at the bottom | the pictures and the pointer share one rectangle |
