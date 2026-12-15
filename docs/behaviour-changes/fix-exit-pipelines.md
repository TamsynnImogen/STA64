# PR #2085: Wait for active graphics pipeline jobs when closing the game

Evidence grade: reproduced on Linux with a cold shader cache, Xvfb and a hardware Vulkan adapter. No inference about other drivers.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Windowed shutdown | All | Closing during compilation could terminate in the graphics driver | On the final frame wait up to 30 seconds for running pipeline tasks, logging a warning on timeout. Ignore unstarted work | Avoid tearing down the device during native compilation |
| Play, headless and dedicated runs | All | Existing scheduling | Unchanged | The wait only runs on windowed exit |
