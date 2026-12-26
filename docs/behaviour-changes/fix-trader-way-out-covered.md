# PR #2844: Visiting traders do not wait for ever where their way out is blocked

A trader's departure ended only close to its goal. Its flight can end short of that: steering stops beside a solid that covers the goal, and the planner stops at the nearest place it can reach (both STA64's own rules). Which way the original's traders leave was not read.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A trader whose flight away from a trading station ends short of its goal, for example because rocks cover the goal | all with traders | Stood there for ever; its order ended and began again every minute, and no other trader could dock | Has left where its flight ends, and the dock is free | The goal cannot be reached |
