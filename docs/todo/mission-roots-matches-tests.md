# Roots mission Lua: messages after a load and the invincible flag's reach (part of #2028)

- [ ] After a save loads, `UI.teamText` still answers the pre-load text (catch-up re-runs the script and restores the mission's team text); the original answers an empty string, because the team text is cleared when the teams are set up for the load (read from the executable and the loader source, static). Fix: `MissionRuntime::after_load()` clears the team text, the catch-up trace records each load tick (controller trace version change) and replay calls it after each recorded load.
