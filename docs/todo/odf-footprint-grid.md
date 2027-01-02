# Station grid cells follow footprintBuffer (#2388)

## Follow-ups

- [ ] [FO4 Roots] The footprint under a `footprintAligned` ghost shows the station-grid cells it covers in one colour. The original colours each cell by its own state: a blocked cell as blocked, the others as clear, or as good for the class (`beneficialBuild`); in Roots a clear cell of a site that is not good is blocked where the class sets `beneficialBuildForce` (read from the hooks, static).
