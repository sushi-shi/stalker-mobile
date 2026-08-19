# M3G/Mascot conformance model

The test sources under
`java/src/test/java/org/stalkermobile/preserved/` model behavior proven common
to the 35-class JSR-184 M3G and 42-class Mascot Capsule lineages, but not to
both software-renderer lineages. They are test-side conformance models, not a
second application module and are not packaged by `just java-build`.

`GameState` currently preserves the shared 101-126 item economy. `ItemType`
replaces raw IDs with names recovered from English text records, equip/use
call sites, and preserved composites. Item 104 is the inert flashlight shown
by its dedicated inventory composite; IDs 105-106 remain explicitly unresolved
because their text records are blank and no consumer establishes their roles.
The six armor tables are represented as typed bullet,
radiation, anomaly, and price fields; those slot meanings agree between the
consumer bytecode and English records 320-325.

For Leather jacket (item 110), all 29 M3G/Mascot payloads contain the exact
four-short record `{10, 0, 10, 200}`. The equip consumer passes indices 0-2 to
the bullet/radiation/anomaly update in that order, the character page labels
those same accumulated fields, and `itemPrice` reads index 3. English text
record 320 independently reports 10%, 0%, 10%, and 200. Its displayed weight
3.0 is a separate tenths-scaled lookup value of 30, not a fifth armor slot.

`just java-test` compares every named armor field with original bytecode across
all 29 M3G/Mascot payloads, including the five JARs nested in ZIP downloads. It
also compares every reviewed item ID and both neighboring IDs with the Russian
N70 baseline, English Nokia 6630 semantic reference, and English K300 Mascot
reference. That narrower full-economy set is intentional: the expanded audit
found at least one genuine non-armor balance delta (Czech N70 changes item 113
weight), which must remain an explicit build variant rather than be normalized
away.

`BalanceProfile` is the first clean composition boundary. It records the
reviewed M3G/Mascot hostile damage/chance, pistol accuracy, enemy-experience
tables, and the Czech N70 item-113/item-114 weight swap. Build manifests select
a profile through `java/reconstruction/builds.toml`; shared gameplay code does not
test device names. The original N70
switches remain unchanged in the canonical evidence tree.

`DialogueScripts` is the first complete common gameplay dataset: 18 speakers
and 44 phases with typed choice layouts and text-ID streams. It is generated
from canonical semantic names, checked for staleness, and reflection-compared
field-for-field with all 29 original rich-build classes. The corresponding
original static initializer has one normalized bytecode shape across the
corpus.
