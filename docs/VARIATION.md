# Variation across builds

`VARIANTS.md` says *what the builds are*. This document says *how they differ*.

## There is no chronology

All 41 JADs declare `MIDlet-Version: 1.1.0`, and `java/reconstruction/builds.toml`
records that no trustworthy build dates survive. The 46 payloads are a
simultaneous port matrix, not a release history. Nothing in this repository
establishes that one build came before another, so "changed" always means
"varies across the matrix" and every difference is symmetric. Do not describe a
difference as an addition, a removal, a fix, or a regression.

## The axes

Three axes, in decreasing order of how much they move:

| axis | values | what it moves |
|---|---|---|
| lineage | m3g, custom-se, custom-general, custom-low | the whole renderer and most of the class tree |
| device | 26 slugs | canvas geometry, key maps, timing, audio, asset resolution |
| language | ru, cz, en | the `d` pack and one or two images |

Measured within the M3G lineage, **device dominates language roughly three to
one**: same-language different-device pairs differ in a median of 23 class
shapes, same-device different-language pairs in a median of 8.

Content decisions cut across all three and are recorded separately, because they
follow none of the axes — see the enemy skins below.

## Scope

18,198 method occurrences collapse to **1,593 distinct method shapes**; 1,578
class occurrences to **541 class shapes** over 134 class names. The entire
behavioural variation surface of the corpus is about 1,600 method bodies.

## The language axis is closed

`java/reconstruction/content/language-axis.toml` records the full result. Across
all 23 same-device pairs the changing resources are nearly a fixed set: `d`
always, then `i10.png`, the manifest, `i2.png`, `antirad.png`, and `g2d`.

Two things make this axis smaller than it looks:

- **The string table is device-independent within a language.** Eight Russian
  and five Czech `d` packs decode to byte-identical text tables. What differs
  between devices inside `d` is the font atlas and sprite tables.
- **Translated prose is invisible to code shapes.** `shape_sha256` canonicalises
  string constants to `String:text`, so a translation only changes a method
  shape when the *number* of string loads changes. That is why exactly two
  shapes corpus-wide carry the `localization-policy` classification.

Czech is the exception that is not purely resource-driven: Czech N70 differs
from Russian N70 in eight class shapes, including the reviewed GameState
item-113/item-114 weight swap.

## Enemy skins are a content policy, not an axis

Only **8 of the 20 M3G builds** ship the four faction skins
(`pbandit`/`pkiller`/`psoldier`/`pstalker`). The other twelve package and
reference `pstalker.png` alone. Assets and bytecode agree in all twenty builds —
there are no missing and no unused skins anywhere.

The split follows no axis. Czech, English and Russian builds appear in both
tiers, and the Nokia 7370 ships a four-faction Russian build beside single-skin
Czech and English builds for the same handset.

**Consequence for the port:** `EnemyVariant.bodyTextureName` in the canonical N70
tree describes the four-faction tier only, and does not generalise to twelve of
the twenty M3G builds. Recorded in
`java/reconstruction/content/enemy-skins.toml`.

## Game logic varies too, not just presentation

Most cross-build variation is layout, text, and resource paths. Some of it is
gameplay. These are the differences found so far by comparing named methods'
constants and call targets across the 29 rich builds.

**How they were found.** `opcode_sha256` strips operands; `shape_sha256` keeps
constants verbatim. A method whose opcodes match across builds but whose shape
does not has identical control flow and different numbers — a pure retune. 191
such groups exist corpus-wide. Classifying each by which build axis determines
its constants leaves a short list that no axis explains, and that is where the
interesting content sits.

### Combat audio is three device tiers

Recorded and machine-checked in
`java/reconstruction/content/weapon-audio.toml`. Every M3G build's code matches
the audio set it actually packages, exactly as with the enemy skins.

| tier | builds | firing sound | tracks shipped | hit vibration |
|---|---:|---|---:|---:|
| pistol-distinct — N70, 6111, 6230i | 8 | track 4 for the pistol, 1 for the three rifles | 6 | 100 ms |
| single-track — 6630/3250, Z140V | 4 | one track for every weapon (6630 plays 3, Z140V plays 1) | 12 / 3 | 100 ms |
| silent — 7370, E50, E60, E61 | 8 | **none — `fireWeapon` never reaches the audio class** | 3 | **200 ms** |

The correlation is exact across all 20 M3G builds: every build that emits no
firing sound also doubles the damage vibration, and every build that does emit
one keeps it at 100 ms. Three tracks alone do not force silence — Z140V also
ships three and still plays one on every shot — so the silent tier pairs no
combat audio with stronger haptics deliberately. Each tier is complete across
cz/en/ru, so language plays no part.

Nokia 6111 packages its six tracks as MIDI where 6230i and N70 use AMR at the
same indices; Nokia 6630 carries both codecs at indices 1–4.

### Weapon recoil is a second, differently-partitioned split

In 16 M3G builds, firing rotates the camera 6° over 200 ms and returns it — and
that animation is skipped entirely while `PlatformUtil.framesPerSecond` is below
10, an adaptive quality drop. The four Nokia 6630 and Samsung Z140V builds have
no animation in the recovered body at all: the camera only settles when the
200 ms window expires, so firing never moves the view.

That set of four is not any audio tier, so the two must not be collapsed into
one device profile.

### Reload leaves the zoom desynchronised in five builds

`reloadWeapon` clears the zoom flag in all 20 M3G builds. In 15 it also calls
`Camera.setPerspective` to restore the un-zoomed field of view. In the other
five — Russian N70, all three 6630 builds, and Z140V — it does not, so the
camera keeps the zoomed FOV while the game believes zoom is off.

Czech N70 restores it and Russian N70 does not, which makes this one of the
eight class shapes behind that pair's language delta — and a reminder that the
language axis is not purely resources for N70.

### Already recorded before this pass

M3G and Mascot differ in hostile damage (`{3,7,9,15}` against `{5,10,13,20}`),
first-weapon hit chance (60% against 30%), and enemy experience (roughly
doubled in Mascot). Czech N70 swaps the item-113 and item-114 weights. All four
live in `java/src/test/java/org/stalkermobile/preserved/BalanceProfile.java`.

## Canvas geometry

Every build in `java/reconstruction/builds.toml` now carries `canvas_width`,
`canvas_height`, `orientation` and `canvas_evidence`. The geometry is derived
from the full-screen `/i<n>.png` images the build actually ships, and
`tools/corpus/validate_java_builds.py` re-derives and enforces it.

The canvas is not always the handset screen. The LG M4410 and Motorola E398
builds draw a **176x208 canvas on a 176x220 device** — `VARIANTS.md` records the
handset, this records what the game draws, and both are correct. The LG C1100
pair ships no full-screen asset at all (its largest image is a 246x146 banner),
so those two rows are marked `device-documented` and rest on `VARIANTS.md` alone.

## Obfuscated class letters are not comparable across builds

The obfuscator assigns single letters independently per build. Russian and Czech
N70 swap `i` with `j` and `k` with `l`. Comparing two builds by internal name
reports four classes as changed on both sides when nothing changed at all.

Any cross-build tool must match on class shape first and fall back to the name.
`tools/corpus/report_build_variation.py` does this; `tools/corpus/analyze_java_variants.py`
avoids the problem by comparing shape multisets rather than named classes.

## Reading the evidence

```sh
just build-diff nokia-n70_ru.jar nokia-n70_cz.jar   # what differs, by name
just build-axis language                                      # what varies along one axis
just build-shapes                                             # who is in each reviewed shape group
```

`build-shapes` is the one that repays reading. The variant ledgers lock shape
membership as `archives_sha256`, a hash over sorted archive names, which cannot
be read back — so until now nobody could see *which* builds shared a reviewed
policy. It recomputes each group from the catalog, prints the names, and fails
if any membership disagrees with the ledger. Across the 14 ledgers it expands
205 shape groups and 44 method-presence sets with zero mismatches, which also
makes it an independent check on the ledgers themselves.

Three Mascot ledgers expand to nothing, and that is the correct answer rather
than a tool failure: `Application`, `GameCanvas`, and `LoadingScreen` are
exact-common at every ordinal across all nine Mascot builds, so there is no
per-shape membership to expand. The tool says so explicitly instead of printing
a bare zero.

## Still open

- **38 of 46 builds have no semantic layer.** `symbols.toml` names classes in
  eight archives, so most differences can be located but not described. The
  language-axis class rollup is mostly `<unnamed>` for this reason.
- **71% of methods have no variant ledger.** The 14 ledgers cover six classes.
- **The device axis is not closed.** Canvas geometry is now recorded; key maps,
  timing and audio policy are not.
- **The ten formerly `unprefixed` builds are English** (2026-08-16), proven
  from payload rather than filename: their decoded text tables are identical
  to known English builds and no table group mixes languages, three ship a
  whole `d` pack identical to an English build, they use no glyph from the
  Cyrillic-only page, and the alphabet each one ships in slot 60 is Latin.
  `language` is now recorded per build with its evidence in
  `java/reconstruction/builds.toml`, and `unprefixed` is no longer an
  accepted value.
- **The Russian and Czech atlas readings are both recovered** —
  `crates/stalker-formats/pages/russian/page` and `pages/czech/page`, each
  confirmed by decoding its build's whole 395-slot table. The Czech atlas is
  not basic-page-plus-appendix: its accented letters sit in alphabetical
  position, so every cell from 10 onwards reads differently from the Russian
  and English atlases. Authored `[[text.overrides]]` encode through these
  pages at bake. The readable `.ftl` catalog exists for Russian only
  (`crates/stalker-content/languages/ru/ru.ftl`, regenerated by
  `tools/corpus/decode_localization.py`, which is Russian-only); Czech has no
  checked-in catalog.
