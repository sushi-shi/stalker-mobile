# Armor acquisition guide

The 3D game defines six armor items (IDs 110–115). The recovered campaign data
only awards five, but this port makes both late suits available after Parent's
coffee-maker battery quest. Merchant stock is unlimited, so buying an armor
does not remove it from the trader. Only one armor can be equipped at a time;
keeping an older suit in the inventory does not stack its protection.

## Normal campaign

| Armor | Price | How to obtain it |
|---|---:|---|
| Leather jacket | 200 | Buy it from the basic trader in `l1s0`, the first stalker camp. The later standard trader in `l6s0` and full trader in `l12s0` also sell it. |
| Chain armor jacket | 400 | Buy it from the same `l1s0` trader (or either later trader). Two authored copies can also be looted in `l9s7`. |
| Mercenary overalls | 850 | Buy them from the standard trader in `l6s0` or the full trader in `l12s0`. Muzzle's bandit-job progression can also award a copy. |
| Stalker overalls | 1,200 | Buy them from the full trader in `l12s0`. Earlier merchant tiers do not stock them. |
| SEVA flak jacket | 3,000 | Pick up the authored suit in `l15s3`. This port also adds the agreed availability aid: after completing Parent's coffee-maker battery quest, the novice `l1s0` trader changes into the military-skinned secret trader and stocks SEVA permanently. |
| Ecologist SSP-99 | 4,000 | No recovered merchant, pickup, dialogue reward, or enemy drop awards it. The port's secret trader stocks it alongside SEVA after the coffee quest. |

## Reliable collection route

1. At `l1s0`, buy the Leather and Chain jackets. Do not sell them later.
2. At `l6s0`, buy Mercenary overalls (or keep Muzzle's awarded copy).
3. Complete Parent's coffee-maker battery quest. On a later visit to `l1s0`,
   buy SEVA and SSP-99; this avoids relying on the late `l15s3` SEVA pickup and
   supplies the otherwise unreachable SSP-99. The secret trader sells only
   those two suits and green military medkits.
4. At `l12s0`, buy Stalker overalls.

The bundled `stalker-save-stats-20-all-items-10000.json` contains one of every
real item type, including all six armors and all seven artifacts. It excludes
the inert flashlight record 104 and unresolved/unobtainable records 105–106.
