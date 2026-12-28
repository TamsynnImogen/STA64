# A2FO ammunition readouts

Refs #2223, #2398. A store at one unit out of eight now shows 13%. A store that is unable to recharge displays its localized waiting caption in recharge mode. A recharging store shows whole seconds rounded up, with a space before the unit. The HUD calculates these values from the selected craft's live store, capacity, provider state and authored rate.

Clean-room behaviour reference: published A2FOExtensions revision 7eaa2c76, A2FOCraftIdentity ammunition row and A2FOEnergySystems reload query. Original-host rendering and community confirmation remain open.
