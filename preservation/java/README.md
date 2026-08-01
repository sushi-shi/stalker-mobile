# Named Java reconstruction

This is a clean, traceable reconstruction, not edited CFR output. Its long-term
shape is a common game core plus explicit shared-family, lineage, device, and
content layers selected by `../builds.toml`.

The first recovered source unit is `common/src/Screen.java`. Its bytecode shape
is identical in all four implementation lineages, and each method's role is
confirmed by `GameCanvas` and `Application` call sites. The item model lives in
`shared/m3g-mascot/`, because the two software-renderer families use different
IDs and layouts. Its `ItemType` enum names 23 proven IDs and leaves three blank
text records unresolved; `GameState` uses typed armor fields rather than raw
array slots. `just java-preservation-check` compares it with the Russian N70
baseline, English 6630 semantic reference, and K300 Mascot bytecode. More
members should be added only after their
class, field, and method mappings are represented in `../symbols.toml` and
validated against `reference/java-symbols.sqlite3`.

This source tree is not yet a standalone build. Exact Java ME API descriptors
are intentionally retained until the common/platform boundary is mapped; fake
MIDP implementations would obscure rather than preserve that boundary.
