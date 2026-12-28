# PR #2935: A2FO ammunition readouts

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Ammunition percentage and quantity | A2FO-enabled craft | A store at one unit out of eight showed 12%. Fractional quantities just below a whole round could appear one round short. | Percentages round to the nearest integer. A quantity within 0.0001 of the next round displays that round. | Published A2FOExtensions 7eaa2c76 craft identity readout. |
| Ammunition recharge state | A2FO-enabled craft | Some unavailable reloads displayed an amount. Nearly full stores still counted down. | At 99.99% capacity the ready caption appears. Otherwise an available reload shows seconds rounded up, such as `3 s`, and an unavailable reload shows the waiting caption. | The selected craft supplies the live amount, capacity, rate and resupply state. |

Refs #2223 and #2398. Original-host rendering and community confirmation remain open.
