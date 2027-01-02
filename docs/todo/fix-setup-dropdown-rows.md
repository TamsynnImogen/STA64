# Open selection lists show every entry (PR #2624)

## Follow-ups

- [x] The setup lists Random first; the original lists it last (read from the executable, static). (done: in the PR of `fix/setup-and-loading`)
- [x] In-game Options: Escape with a list open closes the list first, as on the front end's options pages (#2639).
- [x] Long names run past the right edge of an open list (seen at 1920x1080 with two-word side names); the list keeps the field's width. In a small window (800x600) it is worse: the closed fields shrink with the screen, the list and its text do not. What the originals do with a name too long for the list is not measured. (done: the open list is as wide as its longest entry, in the PR of `fix/setup-and-loading`)
