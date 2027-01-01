# Waits on the lobby table in tests (`test/lobby-seat-wait`)

## Follow-ups

- [x] Between the host letting a joiner in and its first table, the joiner's lobby can show "You do not have the map" without a map name and "No maps found". Show that it waits for the host instead. (done: `Session::waits_for_table`, `fix/frozen-players`)
