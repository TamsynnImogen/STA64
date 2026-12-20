# PR #2374: Launch from the Fleet Operations Data folder

Evidence grade: measured on Linux with the published Alpha 1.01a build and local Roots installations. Windows confirmation pending.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Launch from a host Data folder | Fleet Operations and Roots | Mod selection could list mods that the game and audio failed to mount | An existing Data child wins. Otherwise a directory named Data with a Mods directory or info.ini file is the host layer. | Players can launch from either folder and switch mods without moving game files. |
| Case of the Data folder | Data-based installs | The menu checked one spelling even when mounting accepted another | The menu uses the same case-insensitive lookup as mounting | The two paths must discover the same mods on case-sensitive systems. |
