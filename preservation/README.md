# Java source preservation

This tree is the human-reviewed preservation layer. It is separate from
`reference/decompiled/`, which is generated evidence and must remain unedited.

The preservation model has four inputs:

1. original class-file identities and normalized fingerprints in
   `reference/java-symbols.sqlite3`;
2. unreviewed correspondence candidates in `reference/java-matches.tsv`;
3. reviewed semantic decisions in `symbols.toml`;
4. complete build/source-layer composition in `builds.toml`.

Candidates never become accepted names merely because their similarity score is
high. A reviewed entry must cite behavioral or bytecode evidence and every
occurrence must resolve to the declared build/class/hash in the generated
catalog. Reviewed fields additionally record an exact name and descriptor for
each version occurrence, avoiding false matches when obfuscation reuses a name
for several types. Run `just java-symbols-check` to enforce those invariants.

`just java-builds-check` independently verifies that `builds.toml` covers every
one of the 46 cataloged payload occurrences exactly once, locks its JAR hash and
lineage, and references only existing source layers. `just java-variants`
reports exact and normalized class-tree identities plus per-class deltas from
each lineage representative.

## Reconstruction layout

`java/common/` is behavior proven across all four lineages.
`java/shared/m3g-mascot/` holds the richer shared game-state model that is not
present in the same form in the software renderers. The four explicit
`java/lineages/*/` roots preserve engine forks; device policies belong under
`java/devices/`, and localization/resource selection under `java/content/`.
The canonical preservation baseline is Russian Nokia N70 for its richest M3G
package; English Nokia 6630 is the semantic naming reference. This avoids
inventing a single source variant that never existed while still recovering
shared source where bytecode supports it.

Only high-confidence source should enter the reconstruction. Uncertain field or
method names stay in the symbol map with provisional confidence until call-site
and cross-build evidence supports them.
