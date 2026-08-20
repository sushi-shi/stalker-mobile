# Behavioral differences from the transliteration baseline

## Contract and scope

The strict Rust transliteration and the named Java application use
`nokia-n70_ru.jar`—the Russian Nokia N70 M3G build—as their behavioral
baseline. This document records every **reviewed, semantically understood**
difference between that baseline and another surviving build.

It is not yet truthful to claim that every difference in all 46 payloads is
understood. The corpus contains about 1,600 distinct method bodies, while the
reviewed variant ledgers currently cover six class roles. Hash-only differences
are evidence that behavior varies, but they are not promoted here to a behavior
claim until their operands, calls, and effects have been reviewed.

Accordingly, “all differences” has two precise layers:

1. this document is the complete human-readable index of differences we can
   currently define; and
2. [`java/reconstruction/variants/`](../java/reconstruction/variants/) is the complete
   machine-checked inventory for the class roles reviewed so far.

The final section states what remains unreviewed. Removing that section requires
closing the corresponding bytecode inventory; a passing port oracle is not a
substitute.

No chronology is known. “Differs” is symmetric and does not mean added, fixed,
or regressed. Build membership and hashes come from
[`builds.toml`](../java/reconstruction/builds.toml); the N70 choice is based on source
and asset quality, not age.

## Engine lineages

The largest differences are four separate implementation lineages, not device
tweaks:

| lineage | difference from N70 M3G |
|---|---|
| M3G | Same 35-class JSR-184 architecture; most reviewed variation is device, layout, lifecycle, resources, audio, or balance policy. |
| Mascot (`custom-se`) | Uses Mascot Capsule Micro3D, a 42-class renderer/runtime split, different model and animation formats, and distinct combat balance. It is an adapter, not an M3G subclass. |
| `custom-general` | A 29/30-class software-rendered gallery-shooter engine with a distinct gameplay screen, target-record schema, input worker, screen graph, and inventory IDs. |
| `custom-low` | A smaller 27-class software renderer with another application/input policy and reduced screen graph. |

The software lineages are therefore not “N70 with lower graphics.” Their game
loop and state ownership differ enough that unreviewed methods must remain
lineage-specific.

## Gameplay and content

### Combat balance

Mascot differs from the M3G/N70 balance as follows:

| rule | N70/M3G | Mascot |
|---|---:|---:|
| hostile damage by weapon type | 3, 7, 9, 15 | 5, 10, 13, 20 |
| first-weapon hostile hit chance | 60% | 30% |
| pistol accuracy | 60% | 30% |
| enemy experience | 1,3,0,0,5,7,10,8,10,12,0,14,16 | 2,5,0,0,8,11,15,12,16,19,0,22,24 |

The remaining hostile hit chances are shared. The exact profiles and
cross-corpus checks live in
[`BalanceProfile.java`](../java/src/test/java/org/stalkermobile/preserved/BalanceProfile.java)
and [`game-state.toml`](../java/reconstruction/variants/game-state.toml).

Czech N70 alone swaps the weights of items 113 and 114: it uses 110 and 50
tenths respectively, while Russian N70 and every other rich build use 50 and
110. Both the weight lookup and signed carried-weight update repeat the swap.

### Weapon sound and damage feedback

The 20 M3G builds form three firing-audio policies:

| policy | builds | difference from N70 |
|---|---|---|
| N70/6111/6230i | 8 | N70 behavior: pistol requests track 4; long guns request track 1; hit vibration is 100 ms. |
| 6630/3250 and Samsung Z140V | 4 | Every weapon uses one sound: track 3 on 6630 and track 1 on Z140V; vibration remains 100 ms. |
| 7370/E50/E60/E61 | 8 | `fireWeapon` requests no sound and hit vibration is 200 ms. |

Nokia 6111 packages the six logical tracks as MIDI; N70/6230i use AMR. Nokia
6630 packages both codecs at indices 1–4. The exact asset/code agreement is in
[`weapon-audio.toml`](../java/reconstruction/content/weapon-audio.toml).

### Recoil and reload

N70 rotates the camera by 6 degrees over 200 ms after firing, then returns it.
This animation is disabled below 10 FPS. Sixteen M3G builds share it. The three
6630 builds and Samsung Z140V omit the recoil movement entirely.

Reload always clears the logical zoom flag. Fifteen M3G builds also restore the
normal camera field of view. Russian N70, all three 6630 builds, and Z140V do
not, leaving the camera zoomed while state says it is not. Czech N70 restores
the field of view.

### Enemy appearance

N70 belongs to the four-faction M3G tier and can select `pbandit`, `pkiller`,
`psoldier`, and `pstalker`. Twelve of 20 M3G builds ship and reference only
`pstalker.png`; eight ship and reference all four. This grouping does not follow
language or device, and no M3G build references a skin it does not ship. See
[`enemy-skins.toml`](../java/reconstruction/content/enemy-skins.toml).

### Dialogue, pickup, merchant, and map input

All 29 M3G/Mascot builds share the recovered 18-speaker, 44-phase dialogue
graphs. Device-facing control flow differs:

- the static dialogue database and `advanceDialogue`, which applies every
  quest flag, map unlock, reward, item transfer, travel, and ending action, are
  bytecode-shape identical in all 20 M3G and nine Mascot builds;
- consequently all 29 have exactly one ending, Ghost's finale. The timed death
  screen is a failure state rather than another ending;
- the shared major routes are Rusty's sewerage/radio choice and the campaign's
  one consequential fork at Manikovskiy: sparing him goes directly to
  Kainazovskiy's camp, while killing him routes through the second radio
  broadcast and the otherwise-unused exit-point location before rejoining the
  same finale;
- shared retail quirks include Whistler's refusal still awarding money and a
  Moonlight artifact, Rusty's same-press path handing over the radio even when
  Whistler was refused, and Parent accepting an immediate 500 payment on the
  asking press;

- Nokia 6111 calls an extra HUD refresh after advancing dialogue and clearing
  cached title/text state.
- Mascot K500 has its own dialogue-input shape.
- dialogue setup has two reviewed shape groups, but their user-visible semantic
  difference is not yet defined.
- large-screen builds use distinct map-input, pickup-screen, and merchant-screen
  setup policies; their exact shape membership is locked, but not every layout
  effect has a human-readable description yet.
- 6630 and Z140V use a distinct map-selection commit policy.

These distinctions must not be normalized merely because the dialogue records
themselves are common.

### Modern native/WASM campaign policies

The maintained game deliberately widens `GameState.moneyBalance` from retail
Java's signed `short` to one signed `i32` campaign field. Pickups, dialogue
rewards and deductions, and both sides of merchant exchange use that owner, so
a legitimate balance above 32,767 no longer wraps negative. JSON saves retain
the wider value. The named Java source and strict Rust transliteration remain
16-bit and continue to document the recovered behavior.

The modern merchant sell list also subtracts one carried occurrence per
equipped slot. An equipped item therefore cannot be sold out from under its
slot, while an additional unequipped copy of the same item remains sellable.
Item-transfer screens retain the complete recovered inventory view.

## Input and lifecycle

### N70 versus other M3G devices

- N70 uses the normal Canvas game-action key map. E61 uses a static landscape
  map with hard-coded soft keys, directions, fire, and numeric keys.
- Standard M3G releases one raw key at a time. E61 directly clears the raw key
  without normalization; Samsung clears the entire mapped gameplay-key state.
- N70 renders and yields. 6630 adds a failed-memory-probe recovery repaint loop;
  Samsung adds the same recovery path plus a 20 ms frame throttle.
- N70 conditionally stops audio on `hideNotify` and requests garbage collection.
  6630/Z140V stop their audio path unconditionally and omit explicit GC.
- N70 resumes with explicit GC. 6630/Z140V resume without it.
- N70 application pause/start paths request GC. Seven compact M3G builds omit
  those collections.
- M3G destruction has four policies: immediate save/destroy; deferred destroy;
  6630/Z140V audio stop plus optional `SiteURL` request; and large-screen World
  shutdown plus UI-image release.

Nokia 6230i and 6111 construct/initialize audio in `Application`; standard M3G
does it in `GameCanvas`; Samsung delays it until loading completes.

### Software-lineage key and notification policies

The software renderers have device-specific raw-key maps:

- Motorola uses `-22/-21`; E398 additionally maps positive 22/21 and hard-codes
  its full action map.
- Nokia/Samsung use `-7/-6` soft keys.
- LG uses `-203/-202`; Lu8120 also hard-codes numeric directions.
- Sony Ericsson M600 maps `#` and `*`, includes touch soft-key rectangles, and
  leaves `pointerReleased` empty.
- SGX620 uses a static complete hard-coded map and direct gameplay release.

Twelve custom-general builds call `notifyAll` without owning the Canvas monitor,
catch the resulting exception, and continue. Two legacy L6 builds synchronize
correctly. This historical defect is deliberately preserved. Custom-general
`Application.startApp` has the analogous unsynchronized-notify defect in 12 of
14 builds; the two legacy L6 builds synchronize.

LG C1100 alone exposes LCDUI `<` and `>` commands mapped to `-203` and `-202`;
SGX620 has no command-listener path.

## Loading and resource residency

N70 uses the standard three-second loading splash, thirteen-image bootstrap,
eager `/i0.png` load, standard save reader, and full inventory UI residency.

Differences are:

- 6630 and Z140V allocate five initial image slots, do not eagerly load
  `/i0.png`, and perform a 375×375 allocation probe after a localized warning.
  The three 6630 builds preload audio tracks 1–7; Z140V does not.
- Samsung initializes audio after the probe. 6630 already did so through its
  render/bootstrap path.
- Nokia 6111 explicitly initializes audio in bootstrap and has compact settings
  and save-load tails.
- E60 moves the transition label horizontally and changes one derived vertical
  sprite anchor by one pixel.
- N70-style builds load images 2, 10, 11, and 12 initially. 6630/Z140V load
  only image 2.
- Device families differ in whether resource-operation slots load inventory
  atlases, clear UI images, clear one transient image, or only request GC.
- Sprite-table-derived anchors have separate 6111, portrait-49, portrait-50,
  E60, E61, K300, K500, K700/K750, and S700 policies.

The precise method presence, archive membership, and effects are recorded in
the LoadingScreen and ResourceManager ledgers under
[`variants/`](../java/reconstruction/variants/).

## Application and screen-graph differences

Within M3G, the screen activation behavior is common despite Czech builds using
a different obfuscated interface letter. Normal `showScreen` honors
`Screen.activate`; forced display deliberately ignores its Boolean result.

The software lineages use genuinely different screen graphs and image eviction
policies. Reviewed variants include standard, LG M4410, legacy L6, E398, Lu8120,
V3x selective eviction, clear-all-from-index-10, and Russian-M4410 policies.
E398 additionally clears image 40 and runs GC before waking gameplay.

These are host/lifecycle policies. They must be represented by explicit build
profiles or adapters rather than conditionals inferred from archive filenames.

## Language and display

Language normally changes the `d` pack, selected images/font pages, manifest,
and text. Within a language, decoded strings are device-independent; device
versions of `d` mainly change font and sprite tables. Czech N70's weight swap
and Russian/Czech memory-probe copy are the reviewed cases where code behavior
also follows content/language packaging.

Canvas sizes, orientations, and their evidence are recorded for every build in
`builds.toml`. They range across portrait and E61 landscape layouts. LG M4410
and Motorola E398 intentionally render 176×208 inside 176×220 devices. These
dimensions drive coordinates and resource selection; they are not metadata-only
differences.

## Known varying behavior not yet semantically defined

The following differences are located and machine-locked but cannot yet be
described as user-visible behavior without further bytecode review:

- several GameState shape groups for update, weapon selection/toggle, damage
  feedback, general input, map travel, dialogue setup, pickup, and merchant UI;
- all ten varying M3G `World` methods: runtime-object construction, sublevel
  release/instantiation, third-person model setup, environment configuration,
  world-mode transition, recoil, connection animation, unload, and static world
  tables. Some effects such as recoil are understood, but the ledger still has
  hash-named policies for other groups;
- methods outside the six reviewed roles. Existing ledgers cover GameState,
  World, ResourceManager, LoadingScreen, Application, and GameCanvas; roughly
  71% of corpus methods have no variant ledger;
- most custom-general and custom-low gameplay-engine bodies;
- 38 payloads without a full semantic class overlay; and
- undecoded portions of Czech and Russian glyph pages.

Therefore this document must currently be read as “all verified behavioral
differences,” not proof that no others exist. To close the claim, every method
occurrence must be assigned to a reviewed common body or a named delta, and each
delta must state its inputs, state changes, calls, timing, and visible effect.

## Maintenance rule

Any accepted variant change must update, in the same commit:

1. its machine ledger or content policy under `java/reconstruction/`;
2. this document if the difference is semantically understood;
3. a Java/Rust profile or adapter when the modern implementation supports that
   build; and
4. a live-path scenario when the difference can affect interaction, timing, or
   rendered output.

Use `just build-shapes` to expand hash-locked groups into archive names and
`just java-check` to verify the Java evidence and behavior suite.
