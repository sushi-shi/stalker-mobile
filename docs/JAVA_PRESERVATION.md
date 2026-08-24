# Java bytecode preservation and named reconstruction

## Outputs

Run `just java-symbols` after entering `nix develop`. The command reads
every `.class` entry from the immutable JAR payload iterator shared with the
resource catalog and regenerates:

- `_reference/java-symbols.sqlite3`: relational build/class/field/method catalog;
- `_reference/java-methods.tsv`: flat method fingerprint and resource index;
- `_reference/java-matches.tsv`: conservative, unreviewed class candidates.

Current verified coverage is 46 builds, 1,578 class occurrences, 24,700 fields,
18,198 methods, and 1,770 match candidates. Regenerating the three files twice
produces byte-identical output.

## Baseline and build composition

`java/reconstruction/builds.toml` is the curated composition manifest for all 46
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

All eight representative CFR trees are additionally generated under
`_reference/java-reconstruction/snapshots/`: 264 source files covering the three selected M3G
builds, three custom-general variants, the custom-SE/Mascot reference, and the
custom-low reference. Each manifest locks every source file and corresponding
class/shape hash; `index.toml` makes the complete representative set explicit.
These are reproducible local evidence snapshots, not semantic source. The canonical N70
snapshot contains all 35 classes. Its overlay now marks `GameState` and every
other fully mapped N70 class as `complete-class`; that status is granted only
after the bytecode catalog proves that every original field and executable
method has an accepted occurrence mapping.

The complete named working reconstruction lives separately under
`java/src/main/java/`; its reviewed mapping lives at
`java/reconstruction/mappings/m3g-n70/`. The Tiny mapping assigns evidence-backed
working names to all 35 N70 classes and JADX applies those names at decompilation
time, avoiding unsafe single-letter text replacement. The source currently has
all 35 original class bodies (over 11,000 lines) plus `ItemType`; no method is
wholly absent. It remains a reconstruction worktree rather than finished clean
source: all emitted JADX warning sites have been reconciled against CFR and
bytecode, while `just java-named-check` permits member renames only when the N70
occurrence is accepted in `symbols.toml` and locks the warning count at zero.
The canonical mapping currently applies 1,069 accepted field/method names,
including application lifecycle, the complete `Screen` contract, Canvas input,
GameState item rules, ResourceManager persistence/sprite access, and every N70
`AudioManager`, `IntervalTimer`, `InputState`, `PlatformUtil`, and
`ResourceManager` and `LoadingScreen` field and method, plus the complete
`EmptySceneScreen` and `ConfirmationDialog` contracts. `PlayerNameScreen`, the
common `FramedScreen` base, `ListMenuScreen`, `SettingsScreen`, and
`SaveSlotScreen`, `MainMenuScreen`, the N70 `GameplayScreen` facade, N70 `Hud`,
`EquipmentScreen`, `CharacterScreen`, and `InventoryController` are complete as
well. `ItemTransferScreen` and `TradeScreen` are complete too: their controller
and active-panel fields plus initialization, rendering, carousel switching,
input, and activation methods are named across the four true M3G/Mascot
counterparts without merging their layout policies.
`ItemCarousel` is complete for N70 as well: all 15 fields and ten executable
methods now name bounds, scrolling, selected-item offsets, linked carousels,
player/counterparty counts and cursors, equipment-slot geometry, sprite lookup,
rendering, navigation, and activation. E61/K300's vertical offset is a narrow
layout field, and Mascot has no separate equipped-item overlay method; these
remain explicit profile differences. The sprite lookup switches on `ItemType`
and retains a short-ID overload only at the serialized inventory boundary.
`Application` and `GameCanvas` are also complete whole classes; the archive
keeps software-renderer screen ownership and lifecycle/thread policy separate.
The bytecode catalog makes the result exact: the N70 build has 667 fields and
402 non-constructor methods, and all 667 fields and all 402 methods now have
reviewed mappings. `python3 tools/java/report_named_java_coverage.py` reports the per-class checklist.
Snapshot overlays may use `complete-class` only when the validator can match
every original field and every non-constructor method to the reviewed symbol
map; a source-file link alone is not accepted as completeness evidence.
Reviewed item-weight/price switches and armor tables have already been folded
into the full `GameState` as an enum and typed records. `just
java-typecheck` type-checks the entire named tree against declaration-only
Java ME and JSR-184 API stubs, while `just java-build` packages only application
classes in `target/java/stalker-java.jar`. The compile repair removed all invalid `??`
inferred-type placeholders and recovered bounded control flow where JADX had
misrendered monitor blocks and a level-transition scan. The validator now
rejects any recurrence of those placeholders.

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

Accepted decisions live in `java/reconstruction/symbols.toml`. Each entry records a
semantic name, behavior classification, confidence, evidence, archive, obfuscated
name, and exact class hash. Fields record exact per-version names/descriptors;
methods record descriptors and may lock identical normalized shapes.
`just java-symbols-check` rejects stale hashes, unknown occurrences, duplicate
names, invalid classifications, and mappings that do not span at least two
representative versions.

The reviewed set covers `Application`, `GameCanvas`, `Screen`, `BitmapFont`,
`PlatformUtil`, `InputState`, `World`, `GameState`, `ResourceManager`, and
`AudioManager`, plus `IntervalTimer`, `EmptySceneScreen`, `ConfirmationDialog`,
`LoadingScreen`, `PlayerNameScreen`, `FramedScreen`, `ListMenuScreen`,
`SettingsScreen`, `SaveSlotScreen`, `MainMenuScreen`, `GameplayScreen`, `Hud`,
`EquipmentScreen`, `CharacterScreen`, `InventoryController`,
`ItemTransferScreen`, `TradeScreen`, `ItemCarousel`, `CharacterModelFactory`,
`Z1MeshLoader`, `InformationScreen`, and `ScrollableTextScreen`: 188 class
occurrences, 727 fields across 3,243 occurrences, and 439 methods across 2,084
occurrences. Coverage
includes application lifecycle/transitions, Canvas input/visibility callbacks,
the complete `Screen` contract, RMS persistence, sprite-table access, core
health/carry fields, item rules, and the gameplay update entry point. The
larger reviewed-map totals include variant-only members and symbols
from non-N70 representatives, so they are intentionally greater than the N70
baseline totals.

## Complete GameState recovery and variant boundary

Canonical N70 `GameState` is now structurally complete: 184/184 fields and
48/48 executable methods are named. The recovered model includes the 100-slot
inventory and active count, quest/equipment slots, merchant and pickup lists,
18 speaker-specific dialogue phase graphs and text-ID streams, combat and
armor state, progression, trade, map travel, and world-interaction dispatch.
Names describe proven behavior; they are not claims about the lost original
identifiers.

The audit paired the same class and member ordinals across all 20 M3G and nine
Mascot builds. Most GameState methods form a real common core, but the archive
must retain these reviewed policies:

- M3G and Mascot use different hostile damage/chance, weapon accuracy, and
  enemy-experience tables;
- M3G has three device input families plus camera, map, and inventory-screen
  setup variants;
- Czech N70 alone swaps the weights of item 113 and item 114 in both duplicated
  original weight switches;
- Nokia 6111, E60, and Samsung Z140V contain additional device-specific method
  shapes not covered by the four main semantic representatives.

The static initializer containing dialogue graphs and armor tables has one
normalized shape across all 29 rich builds. Conversely, classes named `g` in
custom-general and custom-low are small unrelated classes and must not be
merged merely because the obfuscated name matches. A clean combined source
therefore needs common domain code plus typed lineage, device, input, balance,
and content profiles, with original bytecode and method hashes as the ground
truth.

This result is executable metadata, not only prose.
`variants/game-state.toml` accounts for all 50 original method ordinals: 33
have one normalized shape across all 29 builds, while 17 methods account for 46
reviewed varying shapes. Together they cover all 79 shapes. Every varying shape
is classified as lineage, device, content/balance, or common semantic behavior
with policy, and a digest locks its exact archive membership. `just
java-method-variants-check` rejects a missing build, ordinal, shape,
reclassified archive set, or incomplete policy entry.

The four main semantic representatives cover 73 of those shapes. Focused,
verbatim CFR evidence under `_reference/java-reconstruction/deltas/` adds Czech N70, Czech
E60, Samsung Z140V, and English Nokia 6111 `g.java` sources for the six missing
shapes. Each focused manifest records its source hash, class hash, and all 50
method hashes. The reviewed variant ledger independently accounts for all 79
rich-build GameState shapes without requiring those generated sources to be
checked in. Every one of the 29 applicable rows in
`java/reconstruction/builds.toml` now selects `m3g`, `m3g-czech-n70`, or `mascot`
explicitly; the build validator rejects a missing or incorrect balance profile.

The same structural treatment now covers M3G `World`. Across its 20 builds, 79
of 89 method ordinals have one exact normalized shape; ten device-policy
methods account for 30 shapes, for 109 total. The nine Mascot `World` classes
are exact within their separate renderer lineage. Three focused `ah.java`
sources—Czech E50, Samsung Z140V, and Czech Nokia 6111—supply the eight M3G
World shapes absent from the full snapshots. The focused-source validator now
proves 188/188 combined GameState and M3G-World method shapes.

`ResourceManager` is structurally complete for the N70 baseline: all 14 fields
and all 23 executable methods are mapped. The reviewed model covers its three
RMS stores, bootstrap stream, resident and transient image slots, primitive and
recursive composite sprite tables, image lifecycle, drawing, and bounds
queries. All eight representative implementations are linked where the
behavior exists; build-specific persistence layouts, image/scaling policies,
and the custom-general async path remain explicit variants.

The rich-lineage ResourceManager audit is complete as an evidence ledger. M3G
contains 26 distinct raw signatures but only 24-26 methods per build: 17
signatures are exact-common, seven universal signatures vary, and two helpers
are genuinely optional, totaling 40 signature/body shapes and 496 method
occurrences. Mascot has a stable 25-method set: 24 exact-common signatures and
four `readSpriteTables` layout bodies, totaling 28 shapes. The signature ledger
records body-level semantic names because M3G's `g()`/`h()`/`i()`/`j()` helper
letters shift when an earlier device helper is omitted; assigning the N70 name
solely by raw signature would be incorrect. Six focused CFR sources cover the
three missing M3G and three missing Mascot shapes.

`LoadingScreen` is structurally complete for N70: all 11 fields and eight
executable methods are named. Its three immutable activation tables and route
table define startup versus transition mode, resource actions, destination
screens, and destination contexts. The archive deliberately keeps the
synchronous N70/E61/Mascot driver separate from the V3x/L6/LG worker-thread
driver. English Nokia 6630 additionally runs a staged warning and 375x375 image
allocation probe before normal bootstrap; its probe image is not mislabeled as
the constructor-owned splash used by other builds.

LoadingScreen now has complete rich-lineage ledgers as well. Across 20 M3G
builds, six of ten method ordinals are exact-common and four varying ordinals
produce 13 policy bodies, for 19 shapes total. These preserve E60 layout,
standard synchronous loading, localized 6630/Samsung 375x375 memory probes,
audio preload/initialization differences, Nokia 6111 bootstrap behavior, and
localized warning tables. All nine Mascot builds share one exact nine-method
shape set. Three focused M3G sources fill every body missing from the snapshots;
the evidence gate now proves 284 shapes across six GameState, World,
ResourceManager, and LoadingScreen coverage groups.

`Application` is now audited across all four lineages. M3G has 14 raw
signatures/21 signature-body shapes across a fixed 12-method class; four
variant-only signatures are descriptor drift because Czech builds obfuscate
the identical Screen contract as `i` instead of `j`. Mascot is exact at 11
methods/shapes and intentionally lacks `forceShowScreen`. Custom-general varies
from 13 to 15 methods and is fully represented by 17 signatures/29 shapes;
custom-low varies from 13 to 14 methods and has 14 signatures/16 shapes. The
ledgers preserve constructor/screen-graph families, exact image-residency
eviction sets, optional indexed-name and LCDUI Command helpers, gameplay-worker
resume synchronization, site-request shutdown, and lifecycle GC policy. They
also preserve a real defect: 12 custom-general builds call `notifyAll` without
owning the monitor and catch the exception, while legacy L6 and custom-low
builds synchronize correctly. Nine focused sources fill all shapes absent from
the snapshots. The evidence gate now proves 361 shapes across ten coverage
groups.

`GameCanvas` is now audited across all four lineages. M3G has a fixed
nine-method table but only two exact-common ordinals; seven varying ordinals
produce 16 policy bodies, for 18 shapes across 20 builds. Mascot is exact at
nine methods/shapes. Custom-general has 11 signatures/24 shapes and optional
M600 pointer callbacks; custom-low has nine signatures/14 shapes. The ledgers
separate obfuscated Screen-layout adapters from real E61, Samsung, E398, M600,
LG, Nokia/SGD, and SGX620 input policy. They also preserve Samsung all-key
release and 20 ms throttling, the 6630/Samsung startup-failure repaint loop,
M600 touch soft keys, per-device font setup, and the 12-build unsynchronized
`notifyAll` defect. Seven focused sources fill every body absent from the full
snapshots. The evidence gate now proves 426 shapes across 14 coverage groups.

`FramedScreen` is structurally complete for N70: all 18 fields and five methods
name its role-major prompt table, paired destination/context routes, selected
text records, content rectangle, and shared dirty-redraw clip. N70/6630, E61,
and K300 retain literal device rectangles, while V3x/L6/LG derive bounds from
resource parts at lineage-specific times. `PlayerNameScreen` is also complete;
the archive preserves five- versus six-column keyboards, three- versus
six-profile limits, raw input policy, and the software-only profile-created
flag.

`ListMenuScreen` is structurally complete for N70: all 25 fields and seven
executable methods name the fixed route tables, selected row, scrolling and
visible-span state, wrapped journal layout, overridable row renderer, animated
cursor, redraw modes, and key routing. The archive does not normalize the
lineages: software builds keep a repaint worker and dynamic context 4, M3G and
Mascot builds keep the wrapped context-3 journal, device cursor sprites differ,
and the observed visible-span boundary policies remain literal. Settings adds
its toggle glyphs through the row hook while SaveSlot replaces the row body.

`SettingsScreen` is structurally complete for N70: its setting-value array and
three executable methods name persistence synchronization, toggling/routing,
and row indicators. N70/Mascot store sound and vibration in an instance array;
software builds keep one static sound value and different audio/worker policy.
The observed `-1` branch remains dormant behavior, not an invented UI meaning.

`SaveSlotScreen` is structurally complete for N70: its encoded glyph-name table
and five executable methods name activation, row rendering, append, removal,
and input routing. The archive retains three-slot N70/Mascot versus six-slot
software capacity, the append-at-capacity precondition, stale trailing entry,
and software-only deletion persistence, timing, and selected-index repair.

The next screen behavior harness should pin the settings 0/1 synchronization,
sound-stop versus software apply policy, indicator 61/62 rendering, and forced
`-1` exception/transition path. Save-slot tests should cover zero/full
activation, append through (but not beyond) the proven capacity, first/middle/
last removal including the retained tail, exact glyph rendering, and input
routing. Variant tests need a fake clock/store to preserve V3x, legacy L6,
Russian L6, and LGC deletion timing and selected-profile repair separately.

`MainMenuScreen` is structurally complete for N70: all 15 fields and 11
executable methods name its profile-aware routes, selection/wrap bounds,
animation state and label positions, stable/directional rendering, activation
actions, and timing. The canonical source repairs three proven JADX defects from
original bytecode: the wait deadline is computed once, context 10 always reaches
`notifyDestroyed`, and original N70 context 15 falls through to context 14
gameplay resume. Other builds keep their observed behavior: English 6630 has
immediate transition completion and a deferred site request, E61 adds background
helpers, and software variants replace busy waiting with a repaint worker and
can expose index-zero Continue for an already selected profile.

The reviewed-map schema now supports exact per-build method occurrences when a
semantic role changes raw name or descriptor, plus explicitly marked singleton
variant members. This records E61's shifted render helpers, 6630's parameterless
transition completion/fallback helper, and its deferred-site flag without
inventing duplicate semantic methods or weakening the normal two-build rule.

N70 `GameplayScreen` is structurally complete as a one-field frame-loop facade:
its six executable methods update `GameState`, render the exact eligible
`World` states and `Hud`, and tear gameplay down to MainMenu context 1. Its
constructor byte and discarded allocations remain neutral artifacts because no
surviving read establishes stronger meaning. The software lineage is a separate
40/41-field gallery-shooter engine with 26 executable methods, a 40ms worker,
targets, aiming, hazards, and HUD; all members are mapped across V3x/L6/LGC.

The software target row is now structurally typed as 11 shorts: anchor X/Y,
cover width/height, allowed/chosen side bits, health, current sprite, timer-pool
index, lifecycle state, base sprite, and weapon item ID. Lifecycle values are
0 spawn candidate, 1 hidden/waiting, 2 entering, 3 active, 4 retreating, and 5
death animation. A lineage-specific named body remains follow-up until monitor
semantics are reconstructed from bytecode; hazard and special-weapon A/B names
stay neutral until their identities are proven.

N70 `Hud` is structurally complete: all 57 fields and 28 executable methods
cover weapon/muzzle-flash rendering, reticle and target labels, health,
radiation and damage feedback, dialogue, world-map travel, terminal/loading
screens, the opening narrative, and money notifications. The semantic map links
only the genuine standalone counterparts in 6630, E61, and K300; software
lineages retain those responsibilities in their distinct `GameplayScreen`.
The variants are not interchangeable bodies: 6630 explicitly loads/unloads the
map background and draws procedural markers, E61 replaces the HUD-frame image
with a packed composite and uses landscape geometry, and K300 adds independent
dialogue-option scrolling, a title helper, and Mascot initialization hooks.
The eventual clean combined source should express this as shared HUD state and
dispatch plus declarative layout/resource profiles and small platform-policy
hooks, while immutable per-build snapshots remain the exact evidence.

The N70 `GameState` recovery is complete: all 184 fields and 48 executable
methods have reviewed semantic mappings. In addition to the typed item/armor
model, it covers combat, progression, inventory, travel, every persisted
speaker phase, and the complete compact dialogue state machine. The compact
record is documented rather than guessed into a generic tree: spoken text
occupies the even text-pair slot, odd slots are choices (`-1` is an intentional
absence), and node bytes give choice counts followed by continuation spans.
The speaker-specific transition machine remains explicit.

Exact per-build method hashes retain real policy differences: K300 weapon
selection and pistol accuracy, M3G/Mascot camera reset behavior, device-specific
shot/hit audio and vibration, E61's vibration-stop tick, K300 dialogue Hud
refresh hooks, and the 6630/K300-only debug inventory overlay. The canonical
`advanceDialogue` case 12 keeps its previously bytecode-repaired three-phase
Hose branch, now protected by a source-structure regression test.

The reviewed N70 `World` is structurally complete: all 145 fields and 87
executable methods are named. It covers active/selected locations and their
closed/unlocked/repeatable rules, sublevel connections, radiation class and
damage state, enemy aim/death/progression state, real/simulation clocks,
recoil, the frame dispatcher, and four aim directions. A semantic `WorldMode`
enum now replaces numeric dispatcher cases while retaining the original short
boundary: `LOAD_REQUESTED=-2`, `LOAD_LOCATION=0`, `SUBLEVEL_CONNECTION=1`,
`PLAYING=2`, `LEGACY_LOAD_ALIAS=3`, `DEATH=4`, `WORLD_MAP=5`, `DIALOGUE=9`,
`ENDING=11`, `FINALIZE_SUBLEVEL_CONNECTION=13`, and
`OPENING_NARRATIVE=14`.

The four builds do not share one renderer object: N70/6630/E61 own an M3G
camera, whereas K300 owns a Mascot renderer/view transform. K300 also stores
the radiation-class row as shorts rather than bytes. These are explicit
variant boundaries. `setWorldMode` remains one semantic operation with four
exact method-shape records because its transition contract is shared while
resource, audio, and renderer hooks differ. The N70 sublevel-connection scan
was verified against bytecode; its exit after the matching connection is a
locked decompiler repair.

The second World tranche makes the lifecycle legible: new-game/location reset,
level parsing and coordinate normalization, object-registry loading, sublevel
construction/release, clock and radiation updates, timed-mode expiry, ending
flow, mode advancement, drawing, and unloading all have exact per-build method
records. The future combined tree should expose shared `LevelData` and state
logic behind `WorldRendererAdapter` and `WorldDevicePolicy`; it must not hide
6630/E61 load delays and group reuse, N70 cleanup behavior, or K300's Mascot
runtime and coordinate rebasing in build-name conditionals.

The level-data tranche names serialized section headers, viewpoints,
transition paths, scenery, M3G-only lights, oriented props, interactive records,
and enemy spawns together with their per-sublevel counts. It also names derived
viewpoint destinations and item requirements, link/radiation interpretation,
camera and aim state, registry columns, and runtime object-ID caches. For type-4
registry entries, bytecode consumers establish that the two special bytes are a
character attachment node ID and an initial M3G animation-time unit (scaled by
100), not generic alternate rendering flags. `ObjectRegistryType` names the
six serialized loader kinds and `RuntimeObjectRole` names placement roles; the
original three-byte loader overload remains the provenance boundary. These records are the evidence for
the future shared `LevelData`; renderer-specific light/runtime construction
remains adapter policy.

`CharacterModelFactory` is structurally complete for N70: its four fields and
six methods distinguish normalized enemy weapon type (unarmed/AK74/Groza/L85),
raw 0..12 body/weapon variant, M3G node attachment and body textures, and
interactive-character model construction. K300 splits enemy construction into
`ad` and special interactive construction into `World ao`. K300's weapon-type
array is consumed but never assigned; preservation records that defect and does
not manufacture intended writes.

`Z1MeshLoader` is structurally complete for N70: all 15 fields and eight methods
name source positions/normals/UVs, expanded M3G buffers, per-material triangle
indices, texture-cache pass lifetime, Z1 mesh loading, and sprite/effect
creation. The 6630 cache has 50 entries while N70/E61 use 100. Mascot `ag`
loads MBAC models, texture atlases, MTRA animation tables, and its scene light;
it belongs in a separate `MascotResourceFactory` behind the renderer adapter,
not in the Z1 parser.

`InformationScreen` is structurally complete for N70: all five fields and six
methods name its page/credits content, wrapped-line state, rendering, scrollbar,
and input. The four linked versions retain their layout policy.

`ScrollableTextScreen` is structurally complete and byte-identical across all
four representative builds. All 21 fields and 11 methods name header/content
bounds, attribute labels and suffixes, wrapping scratch state, clipping,
localized text rendering, and timed auto-scroll. Canonical callers use those
semantic APIs rather than the old overloaded obfuscated names.

## Reconstruction policy

Named application source belongs under `java/src/main/java/`, never under
generated CFR directories. Reviewed mappings, common-family claims, and
lineage/device policies belong under `java/reconstruction/`; generated snapshots
belong under ignored `_reference/`. Screen geometry, key
policy, language resources, and other adaptations stay explicit where bytecode
proves they differ.

The recovered `Screen` interface is the first source unit because its normalized
shape is identical across all four lineages and call sites establish its four
roles. The M3G/Mascot `GameState` item economy is the first executable behavior
unit. A provenance-backed `ItemType` enum names IDs 101-103 and 107-126 from
English text plus use/equip call sites. Item 104's text record is blank, but
its dedicated inventory composite identifies it as a flashlight; it has weight
and price entries but no recovered activation behavior. IDs 105-106 remain
unresolved. The six raw four-short armor arrays are recovered
as bullet/radiation/anomaly defense and price fields, supported independently by
their consumer method and English records 320-325. `just
java-check` compares every enum and boundary ID with the Russian
N70 baseline, English 6630 semantic reference, and K300 Mascot bytecode.
Exact Java ME API types remain in the named Java source until the platform
boundary is fully mapped. Their declarations live in `java/api-stubs/` and are
excluded from the application JAR. The Rust port may use a cleaner native
abstraction, but it must remain traceable to this reviewed model.
