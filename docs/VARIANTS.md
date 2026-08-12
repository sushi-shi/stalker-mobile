# Build classification

All inspected payloads are Qplaze `Stalker` 1.1.0 Java ME builds compiled as
class format 45.3. Resolution labels below describe the intended device canvas,
inferred from the target model and full-screen resources.

This document is the taxonomy of *what the builds are*. `VARIATION.md` covers
*how they differ* — the device/language/lineage axes and what varies along each.
The canvas each build actually draws is recorded per archive in
`java/reconstruction/builds.toml`; it is not always the handset screen listed here.

## Lineage A: Nokia/JSR-184 M3G (35 classes)

This is the most useful lineage for the port. Every build contains three M3G
files and 63 `*.z1` resources, and directly calls `javax.microedition.m3g`.

| Target | Canvas | Languages/downloads |
|---|---:|---|
| Nokia 6111 | 128x160 | `cz`, `en`, `ru` |
| Nokia 6230i | 208x208 | `cz`, `en`, `ru` |
| Nokia 6630 / 3250 | 176x208 | `cz`, `en`, `ru` |
| Nokia 7370 | 240x320 | `cz`, `en`, `ru` |
| Nokia E50 | 240x320 | `cz`, `ru` ZIPs |
| Nokia E60 | 352x416 | `cz`, `ru` ZIPs |
| Nokia E61 | 320x240 landscape | `ru` |
| Nokia N70 | 176x208 | `cz`, `ru` |
| Samsung Z140V | about 176x208 | `ru` |

Recommended references:

- `Stalker_ru_nokn70.jar`: canonical preservation code/content baseline and
  richest/highest-size M3G asset package.
- `Stalker_en_nok6630.jar`: English semantic naming reference and the largest
  audio set (12 audio entries).
- `Stalker_ru_noke61.jar`: landscape rendering and UI reference.
- `Stalker_ru_noke60.zip`: very-high-resolution portrait/UI reference.

## Lineage B: Sony Ericsson Mascot Capsule Micro3D (42 classes)

These builds use `com.mascotcapsule.micro3d.v3` rather than JSR-184. They carry
`*.mbac` models, `*.mtra` animation tables, and indexed BMP texture atlases in a
distinct 42-class implementation.

| Target | Canvas | Languages/downloads |
|---|---:|---|
| K300 | 128x128 | `en`, `ru` |
| K500 | 128x160 | unprefixed, `ru` |
| K700 | 176x220 | `ru` |
| K750 | 176x220 | unprefixed, `ru` |
| S700 | 240x320 | unprefixed, `ru` |

Recommended reference: `Stalker_en_SerK300.jar` for readable strings, with
`Stalker_ru_SerK750.jar` for its larger asset payload.

## Lineage C: general low-resource renderer (29-30 classes)

This family also uses LCDUI/MMAPI without M3G. Device adaptations are more
divergent than in the Nokia family.

| Target | Canvas | Languages/downloads |
|---|---:|---|
| Nokia 6600 | 176x208 | `CZ` |
| Motorola L6 | 128x160 | unprefixed, `ru` |
| Motorola E398 | 176x220 | unprefixed; unique 29-class branch |
| Motorola E1000 / RAZR V3x | 240x320 | unprefixed, `en`, `ru` |
| LG M4410 | 176x220 | unprefixed, `ru` |
| LG U8120 | 176x220 | unprefixed |
| Samsung D600 | 240x320 | unprefixed |
| Sony Ericsson M600 | 240x320 | `en`, `ru` |

`Stalker_ru_mote1000.jar` and `Stalker_ru_motrazrv3x.jar` are byte-identical
intentional aliases. `Stalker_e1000.jar` and `Stalker_en_motrazrv3x.jar` have
identical non-class resources but different bytecode.

Recommended reference: `Stalker_en_motrazrv3x.jar`.

## Lineage D: low-end custom renderer (27 classes)

| Target | Likely canvas | Languages/downloads |
|---|---:|---|
| LG C1100 | 128x128 | `en`, `ru` |
| Samsung X620 | 128x160 | unprefixed |

The English and Russian LG C1100 builds have byte-for-byte identical class
files; their localization is entirely resource-driven. The Samsung build uses
`com.samsung.util.AudioClip` and contains no MIDI/AMR files recognized by the
inventory scan.

Recommended reference: `Stalker_en_lgc1100.jar`.

## Exact duplicate policy

- Removed from the workspace: `Stalker_ru_nokn70(1).jar`, an accidental copy of
  `Stalker_ru_nokn70.jar` (SHA-256
  `6cee6edeff457c3ee89339e148ca02b07b2e84e789c0fe457560ab1ac80346c9`).
- Retained as device aliases: `Stalker_ru_mote1000.jar` and
  `Stalker_ru_motrazrv3x.jar` (SHA-256
  `6aa10a76569a0b0f7cfa9ff8dd54cd0e28039f69bdfd442befc62fba09d995f6`).

Run `tools/corpus/classify.py` to regenerate a machine-readable inventory from the
current workspace.
