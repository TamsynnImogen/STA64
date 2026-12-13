# PR #1910: Use ongoing energy drain for Armada I transwarp gates

| key / rule | profiles | before (STA64) | after | why |
| --- | --- | --- | --- | --- |
| wormholegen lifetime and drainRate | Sta1Classic | Timed closure with no running cost | Open until switched off or unable to pay the next energy charge | Read from the executable, static. The countdown does not control closure. |
