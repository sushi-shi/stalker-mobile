# Java bytecode preservation and named reconstruction

## Outputs

Run `just java-symbols` after entering `nix develop path:.`. The command reads
every `.class` entry from the immutable JAR payload iterator shared with the
resource catalog and regenerates:

- `reference/java-symbols.sqlite3`: relational build/class/field/method catalog;
- `reference/java-methods.tsv`: flat method fingerprint and resource index;
- `reference/java-matches.tsv`: conservative, unreviewed class candidates.

Current verified coverage is 46 builds, 1,578 class occurrences, 24,700 fields,
18,198 methods, and 1,770 match candidates. Regenerating the three files twice
produces byte-identical output.

## Baseline and build composition

`preservation/builds.toml` is the curated composition manifest for all 46
payload occurrences. Russian Nokia N70 is the canonical preservation baseline:
it is the largest surviving M3G payload and carries the richest high-quality
M3G texture package. English Nokia 6630 remains the semantic reference because
its readable text and diagnostics justify names. No trustworthy build dates
survive, so the N70 choice is quality-based rather than a claim that it was the
chronologically latest release.

The manifest composes source in layers instead of pretending that CFR trees can
be merged textually:

- `common`: behavior proven in all four lineages;
- `shared/m3g-mascot`: behavior shared only by the richer 3D implementations;
- one of four `lineages/*` engine/platform roots;
- explicit `devices` and `content` policy layers.

Every manifest row locks archive name, exact payload hash, lineage, language
policy, device policy, and review status. `just java-builds-check` requires a
one-to-one match with the generated database and verifies every source layer.
`just java-variants` computes whole-tree exact and normalized identities and
class-by-class deltas from each lineage representative.

The result confirms that variants cannot be collapsed casually: 46 occurrences
contain 44 exact class trees and 44 normalized class-shape trees. The two whole-
tree equivalences are the intentional Russian E1000/RAZR V3x payload alias and
the English/Russian LG C1100 class trees (whose JAR resources still differ).
Every other build has at least one normalized class difference. Within a
lineage, class names are generally stable but changed shapes are extensive:
non-baseline M3G builds match 10-24 of N70's 35 class shapes, custom-SE builds
match 22-41 of K300's 42, general-renderer builds match 0-23 of V3x's 30 (with
the E398 branch missing one class), and Samsung X620 matches only 3 of LG
C1100's 27. These counts identify deltas for review; they do not prove that
every changed class represents a wholly independent handwritten source file.

## Fingerprints

The class parser consumes original class files, not decompiler text. Every class
has its exact SHA-256. Methods with code have three independent identities:

- `code_sha256`: exact bytecode, including constant-pool indices and operands;
- `opcode_sha256`: instruction sequence only;
- `shape_sha256`: instructions plus normalized constant-pool meaning.

Shape normalization preserves Java/library owners, method names, descriptors,
numeric constants, and resource-vs-text literal categories. Default-package game
owners and member names become placeholders so obfuscator renames and reordered
constant pools do not prevent a match. Game object types in descriptors are
normalized similarly. Raw strings, actual calls, field references, and resource
literals remain separately queryable as evidence.

Class shapes combine normalized superclass/interfaces, field descriptors, and
method shapes. Similarity candidates use method/field multisets plus inheritance
and resource evidence. The tool compares each lineage against an English
representative and compares the four representatives across lineages.

## Confidence boundary

`class_matches` and `java-matches.tsv` are leads, not recovered names. Even a
score of `1.0` can be ambiguous for tiny utility or marker classes. Automatic
output must never edit the reviewed map or named sources.

Accepted decisions live in `preservation/symbols.toml`. Each entry records a
semantic name, behavior classification, confidence, evidence, archive, obfuscated
name, and exact class hash. Fields record exact per-version names/descriptors;
methods record descriptors and may lock identical normalized shapes.
`just java-symbols-check` rejects stale hashes, unknown occurrences, duplicate
names, invalid classifications, and mappings that do not span at least two
representative versions.

The reviewed set covers `Application`, `GameCanvas`, `Screen`, `BitmapFont`,
`PlatformUtil`, `InputState`, `World`, `GameState`, and `ResourceManager`: 27
class occurrences, 24 fields across 75 occurrences, and 32 methods across 105
occurrences. Coverage
includes application lifecycle/transitions, Canvas input/visibility callbacks,
the complete `Screen` contract, RMS persistence, sprite-table access, core
health/carry fields, item rules, and the gameplay update entry point. It does
not imply that the remaining fields and methods in those classes have been
named.

## Reconstruction policy

Named source belongs under `preservation/java/`, never under generated CFR
directories. Only four-lineage behavior goes in `common`; narrower shared
families and all four lineage implementations remain explicit. Screen geometry,
key policy, language resources, and other device adaptations stay separate
where bytecode proves they differ.

The recovered `Screen` interface is the first source unit because its normalized
shape is identical across all four lineages and call sites establish its four
roles. The M3G/Mascot `GameState` item economy is the first executable behavior
unit. A provenance-backed `ItemType` enum names IDs 101-103 and 107-126 from
English text plus use/equip call sites; IDs 104-106 remain unresolved because
their text records are blank. The six raw four-short armor arrays are recovered
as bullet/radiation/anomaly defense and price fields, supported independently by
their consumer method and English records 320-325. `just
java-preservation-check` compares every enum and boundary ID with the Russian
N70 baseline, English 6630 semantic reference, and K300 Mascot bytecode.
Exact Java ME API types remain in preservation source until the platform
boundary is fully mapped. The Rust port may use a cleaner native abstraction,
but it must remain traceable to this reviewed model.
