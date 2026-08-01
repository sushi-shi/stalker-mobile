# M3G/Mascot shared source

This layer contains behavior proven common to the 35-class JSR-184 M3G and
42-class Mascot Capsule lineages, but not to both software-renderer lineages.

`GameState` currently preserves the shared 101-126 item economy. `ItemType`
replaces raw IDs with names recovered from English text records and equip/use
call sites. IDs 104-106 remain explicitly unresolved because their three text
records are blank. The six armor tables are represented as typed bullet,
radiation, anomaly, and price fields; those slot meanings agree between the
consumer bytecode and English records 320-325.

For Leather jacket (item 110), all 29 M3G/Mascot payloads contain the exact
four-short record `{10, 0, 10, 200}`. The equip consumer passes indices 0-2 to
the bullet/radiation/anomaly update in that order, the character page labels
those same accumulated fields, and `itemPrice` reads index 3. English text
record 320 independently reports 10%, 0%, 10%, and 200. Its displayed weight
3.0 is a separate tenths-scaled lookup value of 30, not a fifth armor slot.

`run-corpus.sh` compares every named armor field with original bytecode across
all 29 M3G/Mascot payloads, including the five JARs nested in ZIP downloads. It
also compares every reviewed item ID and both neighboring IDs with the Russian
N70 baseline, English Nokia 6630 semantic reference, and English K300 Mascot
reference. That narrower full-economy set is intentional: the expanded audit
found at least one genuine non-armor balance delta (Czech N70 changes item 113
weight), which must remain an explicit build variant rather than be normalized
away.
