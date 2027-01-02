# Interface and display keys of Roots: follow-ups

- [ ] [FO3 FO4 Roots] The avatar box picture is not part of a saved match: after a load STA64 chooses it again from the craft still there, where the original keeps the first one even when it is lost (read from the hooks, static). Needs a place in the save for client-only state.
- [ ] [FO3 FO4 Roots] Mod list: show the picture (`Screenshot`) and the icon (`Icon`) a mod's manifest names, as the original's mod options screen does (hook, static). STA64 reads both and shows neither.
- [ ] [FO3 FO4 Roots] The avatar is set when a craft is created for the local player (read from the hooks, static); STA64 takes any craft the player owns, so a captured one fills an empty avatar box too.
- [ ] [FO3 FO4 Roots] `render/stock/select_highlight.rs`: only the two colour shares are tested. Add a test of `collect`: another player's unit and a class without the key stay dark, selected wins over hovered, and the highlight goes when the unit is deselected.
- [?] [Roots] A unit with `selectHighlight`, selected and then only under the pointer: compare one frame of each with the original, on a map with a dark and one with a bright ambient light.
- [?] [Roots] Which craft fills the avatar box when a match starts with several that have an `avatarBoxIcon`: STA64 takes the lowest id, the original the first it creates.
