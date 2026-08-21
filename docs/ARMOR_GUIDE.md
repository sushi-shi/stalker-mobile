# Armor acquisition guide

The 3D game defines six armor items (IDs 110–115), but the recovered campaign
normally makes only five obtainable. Merchant stock is unlimited, so buying an
armor does not remove it from the trader. Only one armor can be equipped at a
time; keeping an older suit in the inventory does not stack its protection.

## Normal campaign

| Armor | Price | How to obtain it |
|---|---:|---|
| Leather jacket | 200 | Buy it from the basic trader in `l1s0`, the first stalker camp. The later standard trader in `l6s0` and full trader in `l12s0` also sell it. |
| Chain armor jacket | 400 | Buy it from the same `l1s0` trader (or either later trader). Two authored copies can also be looted in `l9s7`. |
| Mercenary overalls | 850 | Buy them from the standard trader in `l6s0` or the full trader in `l12s0`. Muzzle's bandit-job progression can also award a copy. |
| Stalker overalls | 1,200 | Buy them from the full trader in `l12s0`. Earlier merchant tiers do not stock them. |
| SEVA flak jacket | 3,000 | Pick up the authored suit in `l15s3`. This port also adds the agreed availability aid: after completing Parent's coffee-maker battery quest, the `l1s0` trader stocks SEVA permanently, so it can be bought before the endgame. |
| Ecologist SSP-99 | 4,000 | It has complete icon, description, price, weight, and protection data, but no recovered merchant, pickup, dialogue reward, or enemy drop awards it. It cannot be obtained in an ordinary campaign; use the all-items save or a debug grant to inspect it. |

## Reliable collection route

1. At `l1s0`, buy the Leather and Chain jackets. Do not sell them later.
2. At `l6s0`, buy Mercenary overalls (or keep Muzzle's awarded copy).
3. Complete Parent's coffee-maker battery quest. On a later visit to `l1s0`,
   buy SEVA; this avoids relying on the late `l15s3` pickup.
4. At `l12s0`, buy Stalker overalls.
5. SSP-99 requires the supplied all-items save/debug grant. There is no
   legitimate sixth acquisition route in the surviving 3D campaign data.

The bundled `stalker-save-stats-20-all-items-10000.json` contains one of every
real item type, including all six armors and all seven artifacts. It excludes
the inert flashlight record 104 and unresolved/unobtainable records 105–106.
