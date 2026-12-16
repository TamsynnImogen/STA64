# Roots Monitor hooks run in the original's bucket order

## Follow-ups

- [ ] Condition monitor hooks on Roots: the loader walks a copy of the hook map, so a hook that an earlier hook of the same walk unhooks still runs, a hook added during the walk does not, and each hook's kind is read when the walk reaches it; STA64 skips hooks removed during the walk and takes the kinds before the poll. Read from the loader source and the executable, static. Decide per profile and add a test. (#2028)
- [ ] Condition monitor polls on Roots: the loader takes its copy of the hooks after the monitor's condition has run, so hooks the condition adds or removes count in that poll; STA64 takes the hooks of every monitor before the first condition runs. Read from the loader source, static. (#2028)
