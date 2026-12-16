# Roots engine systems: final leftovers (part of #2028)

- [ ] An Armada II family `Damage*` call whose points go beyond the system's hit points passes the rest on to the hull in the original (the system damage routine returns the overflow and the craft's damage routine applies it to the hull); STA64 drops it (interim, `a2_script_system_down`). Read from the executable, static. (#2028)
