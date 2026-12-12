# PR #1819: toggle commands and the command hotkey table

Evidence grade for every row: read from the executable, static (stock Armada
II; the palette routines are the same in both Fleet Operations hooks and the
Roots engine; only the data differs), and read from data for which commands
and labels each install pairs. Not measured in game. Armada I reads neither
key and is unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| transport button look (stock HUD) | Sta2Classic, Fo3, FleetOps4, Fo4 | lit only while the transport pick was armed | also lit while any selected unit that takes the command is transporting | the engine draws the transport command active while a selected unit transports |
| `isToggle` (transport button and key, stock HUD) | Sta2Classic, Fo3, FleetOps4, Fo4 | a press while transporting armed a new transport pick | a press while the button is lit stops the running transport and arms nothing; a mod command without `isToggle` keeps the old press | a toggle command in its active state is given at once as "off" |
| `isToggle` on a recrew command (stock HUD) | Sta2Classic, Fo3, FleetOps4, Fo4 | not read | a press while the recrew button is lit sets recrew off (the stock data sets no such toggle) | same rule |
| `commandHotkeys`: recrew key (stock HUD) | Sta2Classic, Fo3, FleetOps4, Fo4 | no recrew key; the repair key with a station selected only said that no ship can be repaired | the install's pair gives recrew a key: with a station that can recrew selected it toggles recrew, with a ship the same key still repairs where the install binds both to one key | the palette runs every pair whose key is down; the selection decides which command takes |
| `commandHotkeys`: order keys (stock HUD) | Sta2Classic, Fo3, FleetOps4, Fo4 | fixed keys for transport, attack, guard, patrol, repair, priority repair, scout, search and destroy, decommission | the same keys, but only for commands the install's table pairs with a label; each key presses its command's button, so a decommission key whose command needs no target decommissions at once instead of arming a pick | the engine takes command keys from the table and checks them like a button press |
| key settings: the new recrew key | all (settings are shared across installs) | any action could be rebound to the key Roots uses for recrew | a saved binding that puts a non-palette action on a recrew default key now conflicts and is reset to its default at load; two palette commands from the hotkey table may share a key, as repair and recrew do by default | each game's input map binds recrew there; the selection decides between palette commands on one key |
