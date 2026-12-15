# PR #2130: Roots condition monitors run their hooks in id order

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Condition monitor hook order (`Monitor:hook`, `Monitor:stop`) | all mission Lua profiles | Hooks of the selected kind ran in the order they were added | Hooks run in hook id order (byte order of the id string), `OnStop` hooks included (read from the loader source, static) | The loader keeps a monitor's hooks in a map by id |
