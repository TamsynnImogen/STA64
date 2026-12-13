# General UI and usability checklist

Run on 4:3, 16:9 and ultrawide if available. Record the tested HUD (Stock, Refit or LCARS) and render look independently. Use [the result template](README.md#checklists-and-recording-results).

| ID | Exercise and expected outcome | Status |
|---|---|---|
| U-01 | Open menus and options, select faction/avatar and map, enter the game and return. Verify keyboard and pointer inputs on every screen and inspect missing-avatar fallback. | NT |
| U-02 | Check loading tips, mission objectives, briefing and pause text for layout, legibility and clipping. Check full-screen and windowed modes. | NT |
| U-03 | Watch deployment including skip. Resource counts, simulation tick and unit orders stay fixed until battle begins. Check arrival and departure effects and that controls unlock at handover. | NT |
| U-04 | Select a combat ship, engineer, constructor and station. Test order and visibility of command buttons, unavailable states, resource/tech tooltips, font, art and colour. | NT |
| U-05 | Exercise build hotkeys, function keys, control groups, formations and rebinding. Compare clicking a command cell with its key and include OS details. | NT |
| U-06 | Move and issue enabled warp orders using the minimap. Compare destinations, camera recentering/zoom, latency and cursor with orders from the world view. | NT |
| U-07 | In Stock and Refit, inspect shields at several charge levels, nebula brightness, yard animations, specular highlights and selection indicators at different zooms. Compare the Stock selection bubble around a small ship and a large station with the original. In Refit, compare a planet's lighting from the main and action cameras while both are visible. | NT |
| U-08 | Use save/load, victory/defeat, menu return and repeated launches. Verify the prior match's selection, input and HUD state are cleared. | NT |

## Investigating a campaign minimap click

For #1464, use the final Federation mission in the Armada II campaign. Keep the
save, speed, camera position, window size and selected ships the same for both
passes. Set `STA64_RADAR_TRACE=manual` for a mouse pass and
`STA64_RADAR_TRACE=automated` for a scripted pass. Capture standard error to a
private file. These are run labels. OS-injected clicks can look identical to
mouse clicks. Unset the variable after the test.

1. Left-click near the planet, then zoom out. Record the screen. Compare the
   before and after focus and distance, tactical mode, script lock, shot count
   and cutscene state. Repeat after the script releases the camera.
2. With one stationary ship selected, right-click an open destination. Repeat
   while moving and with the queue modifier held. Note the click frame, map
   point, selection, queue modifier, movement modifier and Alt state.
3. Follow the unit and sequence from the command tick to rejection or the first
   position change. A queued ship may still be following an earlier leg. Check
   the previous target and remaining legs before attributing motion to the
   latest click. Compare simulation ticks with the game clock and recording.
   Send the two traces and a Ctrl+F12 capture through the private reporting
   channel.
