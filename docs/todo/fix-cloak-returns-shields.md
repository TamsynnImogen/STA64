# What else sees that the shield generator is off (fix/cloak-returns-shields)

- [x] Armada II family: while a nebula, a cloak or a crew transfer keeps a craft's shields down, the original's shield generator is off (read from the executables, static). STA64 only held the shields; the panel, the icons, the model's glow, a script's questions, the repairs and a hit's location roll said on. (done in fix/shield-generator-counts-as-off: they all ask `system_holds.rs`. A ship's automatic specials never ask for the shield generator.)
