# PR #2461: Use the four Armada I start modes and independent setup amounts

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Starting fleet | Armada I skirmish and host | The normal race fleet replaced the seat's map fleet | Use the selected `minimalUnits#`, `standardUnits#` or `superUnits#` list or leave the map fleet in place | The original offers four modes. Entering the super mode sets the seventh technology level once |
| Starting balances | Same | Setup had one shared resource control and fell back to header values | Offer separate dilithium, crew and officer choices. Pass their numeric values through presets, the lobby, launch and recordings | Changing the mounted numeric rows changes the original's initial balances |
| Map stock | Same | Setup lost the BZN team values | With the map fleet selected, use each seat's team row. Keep a ship or station alone. A seat without either receives its normal race fleet | The officer total includes stations already on the map. A newly placed station adds to it |
| Match interchange | All | The launch options did not carry the new selection | Network protocol 110 and save container 8 carry the choice. Earlier supported replay layouts still decode | The host's chosen numbers must survive different local menus and replay |
