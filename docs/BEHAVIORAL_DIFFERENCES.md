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

They also behave as real corpse/stash containers under the shipped
`safe_transfer_pickups` policy. If the carry-weight gate refuses an item, it
stays in the loot list. Giving an item from the player panel moves it into the
container instead of destroying it, allowing the player to make room without
leaving the screen. The strict gameplay oracle clears the policy and retains
retail's unconditional removal on both sides.

Shipped audio overlays one-shot effects (`AudioDirector::overlapping_effects`,
on by default). The recovered `AudioManager` owns a single channel whose every
start interrupts the active track, so a footstep silences the shot before it
and a reload silences the footstep. With the divergence set, each effect plays
as an independent voice — the way the SoC Geiger click always has — while the
menu channel keeps the recovered stop-then-start edge and every explicit stop
silences the voices together with the channel. Each track owns at most one
voice: a retrigger rewinds it, so the walk cycle restarts the recovered way
instead of layering phasing copies of itself, and concurrent voices are
bounded by the five effect tracks. Relatedly, the transition walk's footstep
pulse (`legMillis % 800 < 100`) is edge-latched per window: the recovered
per-frame refire inside the window was an artefact of the ~10 fps paint
clock, and a modern frame rate would fire it several times per step. The
strict oracle's recovered cadence puts one frame in each window, so the
latch is invisible to it. Clearing the flag restores the recovered
interruption exactly; the menu-audio oracle route never plays a gameplay
effect, and a pinned director test keeps the recovered policy compiling.

Shipped play has exactly one loot path (`corpse_clear_rewards`, on by
default): winning a room grants no ordinary item by itself, whatever the
player's carry weight. Clear rewards that are records rather than things —
quest keys, money denominations, the map unlock, the radio flag — are
granted at the clear with their ordinary notifications, so no money row can
ever masquerade as searchable "loot". The remaining real items stay in the
per-section `clear_reward_items` table — the one owner of unclaimed loot —
and one fallen enemy, chosen by the campaign's seeded generator, becomes the
searchable body that opens them. The body is not a parallel mechanism: it is
one more interactive row (`SEARCH_SECTION_SPOILS`, in the same authored code
gap as the two shipped l0 bodies), so the select cursor,
`findNearbyDialogueTrigger`, FIRE dispatch, and the l0s0-style transfer
screen are literally the same logic. Closing the screen returns anything
left to the table on the same corpse and the row persists; an emptied body
retires its row. Leaving the location abandons unclaimed spoils, and a later
revisit re-arms the room exactly as the recovered reload always did. The
strict gameplay oracle clears the policy to retain the recovered
`awardLevelCompletionItems` grant at the kill. A standalone ambush stages
its spoils on the corpse under either policy, because the encounter is
itself an addition with no recovered award to return to; its separately
rolled road reward joins the same table through the same classification.

The first PDA the player acquires is shipped permanent kit beside the
recovered pistol: one `items::permanent_kit_occurrence` predicate backs the
sale guard, the gift guard, the slot removal, and the trade sell list, and
it protects exactly the first-acquired occurrence — spare PDAs trade like
ordinary goods. Merchants stock the PDA only while the player carries none:
the l0s0-body safety net remains for whoever missed it, but the moment one
is owned it is the protected occurrence, which no sale or gift can remove,
so the trader row would be dead stock and disappears for good. Its
equipment-screen soft key reads "use" rather than "take" — the PDA is a
tool whose action opens the map, classified beside the medkits in
`items::inventory_slot_action`. The shipped main menu also drops the recovered "Play more
games" and "Exit" rows — a web page has nowhere to exit to and the 2007
portal is gone — and the shipped PC key map keeps one key per action
(E soft key, T first aid, X return through the door, Z PDA map, F/F11
fullscreen), retaining the recovered digit and F1/F2 aliases unlisted.

An `auto_pickup` user setting (gameplay settings subwindow, off by default)
grants the remaining ordinary items directly at the clear as well, each
announced by its item notification; the search body then never appears. The
host persists it beside sound, vibration, aim assist, auto reload, and
recoil in the same profile record.

The shipped pistol must be reloaded once its clip empties. The recovered
`fireWeapon` refilled it to twelve in the same frame it reached zero, so the
pistol never reloaded and its recovered reload animation was unreachable;
its ammunition remains infinite, so that reload consumes no magazine item and
always succeeds. Like the inventory policies above this is a `GameConfig`
flag (`modern_reload_flow`) the gameplay oracle clears, so the reference
comparison keeps the recovered same-frame refill.

The same flag also lets a weapon change cancel a running reload.
`selectWeaponSlot` drops the request outright while one is in flight, which
leaves the equipment screen and the player's hands disagreeing: the screen has
already emptied the slot, and its frozen clock means the reload cannot expire
while the player is in there, so an unequipped weapon stays in hand
indefinitely. Nothing is lost by cancelling instead — the recovered
`reloadWeapon` spends the magazine and refills the clip when it *starts*, so
only the animation remains to interrupt. Gate:
`stalker-engine/tests/whistler_camp.rs`, which drives both the shipped switch
and the recovered refusal.

Combat itself is retuned around that recoil. The recovered hit test is a
generous box — ten degrees of yaw either side of the enemy and its pitch
window padded by five — which on a 176x208 canvas is about a third of the
screen wide, so a visibly-off cursor still counted as pointed at the target.
With recoil on, the shipped game narrows that to the reticle: two degrees of
yaw and the body's own unpadded pitch extent. Turning recoil off restores the
recovered box along with the recovered kick, so the forgiving original is one
setting away.

Weapons and enemies are balanced against each other where the recovered game
balanced neither. It had no enemy health at all — one successful accuracy roll
called `recordEnemyDefeat` and killed anything — and its four weapons differed
only in how often they hit, so the later one you carried was strictly better
with nothing given up. The shipped game instead gives every enemy weapon
subgroup its own hit points and makes each player weapon trade accuracy for
damage.

| Weapon | Accuracy | Damage | Magazine |
| --- | ---: | ---: | ---: |
| Fort-12 pistol | 45 | 1 | 12 |
| AK-47 | 35 | 3 | 30 |
| Groza OC-14 | 60 | 2 | 20 |
| Enfield L85S | 85 | 2 | 25 |

| ID | Faction | Weapon subgroup | HP |
| ---: | --- | --- | ---: |
| 0 | Bandit | special slot-0 attack; AK model | 1 |
| 1 | Bandit | AK | 2 |
| 2 | Bandit | Groza | 2 |
| 3 | Bandit | L85 | 3 |
| 4 | Killer/mercenary | AK | 3 |
| 5 | Killer/mercenary | Groza | 4 |
| 6 | Killer/mercenary | L85 | 4 |
| 7 | Stalker | AK | 2 |
| 8 | Stalker | Groza | 3 |
| 9 | Stalker | L85 | 3 |
| 10 | Military | AK | 4 |
| 11 | Military | Groza | 5 |
| 12 | Military | L85 | 6 |

The pistol remains the infinite-ammo fallback; the AK-47 hits hardest and
misses roughly two shots in three; the L85 almost never misses. Recoil follows
the same split — the AK kicks hardest by a wide margin. The damage enemies deal
back is untouched. The four localized inventory descriptions retain their
authored prose and labels, but presentation replaces their obsolete accuracy
and damage numerals from the same live weapon table used here.

The blood billboard is drawn on every landed shot rather than only on a kill.
The recovered game showed it in `recordEnemyDefeat` alone, which was complete
then because a landed shot *was* a kill; with hit points, a survivor that
never bleeds reads as a miss.

All of these numbers are authored data, not code: the shipped tables live in
`crates/stalker-content/definitions/shipped.toml`, the recovered ones —
which state the one-roll kill as damage 1 against hit points 1 — in
`recovered.toml`, and a session runs on whichever set its content carries.
The play tree bakes the shipped source as its `definitions.toml` member; a
raw JAR (museum and oracle input) has none and imports the recovered set.
No flag selects a table or a graph. The one surviving policy here is
`derived_accuracy_stats` (formerly `modern_weapon_balance`): the derived,
upgrade-respecting accuracy stat versus the recovered overwrite-per-shot
field. The Coward and Parent conversation variants are
`[[dialogue.variants]]` rows in the shipped definitions; the recovered set
names none, and `pda_map` and `fixed_parent_quest` no longer exist.

Three rules are the player's own choice instead, reached through a Gameplay
subwindow of the settings screen (Settings > Gameplay): the recovered enemy
aim snap and auto reload — pulling the trigger on an empty magazine works the
action instead of doing nothing — both **off by default**, and the recovered
weapon recoil, **on by default** because it is what the original does.

The recoil itself keeps the recovered `(6 * elapsed) / 200` rise over 100 ms
but replaces its single shape with one pattern per weapon, and settles the
kick *into* the aim rather than rolling it back: the gun stays where the shot
put it and the player pulls it down. The pistol taps almost vertically, the
AK-47 climbs hardest and walks left before swinging right, the Groza is
tighter and leans one way, and the L85 rises slowest and straightest. Each
pattern is deterministic and cyclic, so a burst always climbs the same way
and can be learned; a shot fired while the last is still rising settles that
one first, so fast fire recoils no less than slow fire. Two recovered details
are deliberately dropped — the original skipped the rotation
below ten measured frames a second, a concession to 2007 handsets. That gate
depended on `PlatformUtil.framesPerSecond`, a per-paint sample no modern
frame loop reproduces meaningfully (the browser measured 1 while really
running at 60), so the port drops it and lets the setting be the only
suppressor. A rifle still needs a spare magazine, so an empty trigger pull stays
inert exactly when a reload would be, and the refill lands as the reload
starts, matching the recovered rifle reload. The subwindow also keeps either
settings list inside the recovered content window without a scrolling
viewport. Hosts persist both flags in the settings record beside sound,
vibration and the language; shorter older records read the missing flags as
off.

The paused world also draws a localized title in the recovered amber
highlight face, centered. The recovered build froze the world and drew
nothing, which is indistinguishable from a hung game; content with no
language tree keeps the recovered silence.

The scripted third-person walk wears the equipped suit's faction body: the
chain armour jacket is bandit gear and the mercenary overalls are the
killers', while every other suit and the unarmored walk keep the stalker
body. Presentation only — no gameplay stat, aim window, or save field
changes — and single-skin builds keep their one recovered body.

Accepted campaign addition: once Whistler was rescued (the first-aid quest —
never after his death or a refusal, which leave `gave-first-aid-to-whistler`
unset) and Parent's coffee-maker battery quest is complete (the same phase
that promotes the secret trader), the campaign level construction appends one
interactive to `l1s0`: Whistler seated at the campfire with his recovered
body object and speaker trigger. His trigger opens the modern one-line
`whistler-camp` dialogue ("Go away, stalker.", localized through the language
tree), never the recovered l4 rescue graph. The instance is appended, so
every recovered interactive keeps its index; the museum's inspection
construction never adds it. Gates: `stalker-engine/tests/whistler_camp.rs`
and the `n70_chrome` dismissal render test.

Every static modern-game level is repository-owned source under
`crates/stalker-content/levels/`. The play exporter compiles those TOML records
and copies the resulting `l0`-`l22` members; it never transforms an archive
level. The archives, strict transliteration, gameplay oracle and museum keep
reading the untouched originals. The campaign edits exist in the original
format's own terms:

- **l2s2's mercenary.** The authored room is three bandits, and by that point
  in the campaign a bandit dies to one shot of anything, so it closes the
  level on nothing. The rightmost of the three — the shooter behind the
  fence, enemy index 2 — ships as archetype 6, which carries three hit
  points, the heaviest recovered attack row, and the mercenary skin. The
  archetype is the only edit; weapon, skin, kill experience and hit points
  all derive from it because the map stays the single owner.
- **The opening room's PDA.** The body that recovers the field first aid kit
  ships with trigger 27, which offers the kit *and* the PDA through the
  recovered transfer screen, so nothing recovered is traded away. 27 and 28
  sit in the gap the recovered codes leave between the quest award at 26 and
  the scripted run from 50.
- **The cordon turning-tutorial body.** One body is appended to `l0s0` behind
  the two rocks at `[5.18, 0.0, -2.76]`. The corpse is reversed so the rocks
  hide it except for one hand. The recovered l0s0-to-l0s1 path and camera are
  unchanged.
  Trigger 28 remains inert until l0s1's two bandits are dead, after which it
  offers the leather jacket and one anti-radiation complex through the
  recovered transfer screen. The record is appended, so every imported
  interactive keeps its index. `l0s1` itself is unchanged and keeps the
  recovered combat lock: kill both bandits, then return for the body or leave.

Six additional sources are standalone encounter maps: `l17` copies l0s1,
`l18` copies l3s0, `l19` copies l8s0, `l20` copies l10s7, `l21` copies l7s9,
and `l22` copies l13s0. Each contains one section and has no connection back
into its source level.

Gates: `stalker-content`'s source compiler tests and
`stalker-play-export/tests/level_sources.rs`, which pair every compiled room
with the N70 member imported once to create it and prove the fifteen untouched
levels remain byte-identical.

### The PDA and its map

The recovered game has no map of a location at all: the world map screen
travels between locations, and inside one there is nothing but the room you
are in. Item 106 exists in the recovered tables with an icon, a weight (0.3)
and no description, no price, and no use — the original never put it in
anybody's hands. The shipped game makes it the PDA: 200 in the first two
merchants' stock (at the head of it, where the player's own inventory sort
also puts it), on the opening room's medkit body, and openable from the
equipment screen or directly with `Z` while it is carried.

What it opens is a map of the level, gated on the item and on the level
having one. The picture is rendered once at export time from a single angled
camera — the museum's framing, closer — together with a per-pixel room index,
so the screen only composites: a room the player has stood in is drawn, a
room whose door they have reached glows faintly, and everything else is
black. WASD pans it, `q` recentres, and the pan is clamped to what the
picture can actually show plus half a window of overscroll. Its description
is authored into text slot 316 — blank in every surviving build — in the
recovered layout: prose, then the price row, then the weight row.

The feature is content, not a flag: the shipped definitions price the PDA,
admit it, and stock it, while the recovered set refuses item 106 outright —
so a session over the raw JAR (the oracle's input) simply has no PDA, and
`pda_map` no longer exists.

### Notifications, ambushes, and repaired quest choices

The smaller shipped divergences, most of them `GameConfig` flags the oracle
clears:

- `item_notifications` adds picked-up items and character-level increases to
  the money notification system. Money, items, and levels share one
  right-side FIFO and a short empty beat between entries, so several rewards
  remain visible and consecutive copies do not look like one held icon.
  Level loads do not announce a location name; in particular, standalone
  encounter rooms never borrow the name of the campaign room whose geometry
  they copied. Purchases and items taken through an open exchange screen remain
  quiet because that screen shows the transfer itself.
- `random_encounters` ambushes the road to the three camps. Travelling to a
  camp rolls once at departure (30%) and, on success, chooses a fraction along
  the line from its start marker to its destination. The marker reaches that
  point before one of the six standalone maps above loads, restocked with the
  most experienced of the appropriate band, 30% of them promoted a faction
  higher. The map draw excludes any pool room copied from the journey's
  origin level *or from the previously visited one* — walking out of a
  location and being ambushed in a copy of a room the player was just in,
  even one camp hop later, reads as the same level again rather than an
  ambush; older déjà vu stays possible, back-to-back never is. The
  previous-location memory is session state, never saved. The three
  ambushed destinations (1, 6, 12) source no pool room, so no destination
  filter is needed. Clearing it restores the map at the same fractional dot and
  preselects—but does not automatically resume—the destination. Completion
  recomputes that dot from the encounter's stored origin, destination and
  fraction; it does not reuse the origin or trust a transient animation
  marker. On that reopened map, confirming the origin is a real journey back
  the way the player came rather than the recovered map close — mid-route
  the marker stands at no location, and closing the screen would strand them
  in the standalone ambush room. That reopened map also drops the
  recovered current-location courtesy: a spent one-time origin disappears
  entirely (no table lists it, and a return would reset its state), while
  a camp origin stays reachable through its repeatable entry. Any leg starting from the fractional dot,
  forward or back, cannot immediately roll another encounter, and a
  zero-length journey (the recovered reload-in-place confirmation) never
  rolls one. Both departures from the mandatory l0 tutorial to l1 are safe:
  neither l0s1-to-l1 nor the l0s0 return route rolls an encounter.
  Encounter combat does not inherit the route origin room's campaign clear
  bit. Once the final enemy finishes falling, its rendered corpse becomes a
  searchable body holding every item from the copied room's deterministic
  clear-reward array; none is granted directly and no screen opens by itself.
  The roads to `l1` and `l6` add their 35%-chance magazine, money pickup or
  medkit to that same body, while the road to `l12` has no additional rolled
  reward. Every connectionless encounter map, including l21s0, restores the
  map after its last enemy.
- Kill experience is definitions data, not a flag. The recovered
  `QuestReward` switch pays nothing for the Groza and Enfield bandits and
  the AK military, so most of a bandit camp is worth no experience at all;
  `recovered.toml` keeps those zeros and `shipped.toml` pays something for
  every defeated enemy. Which table a session runs on follows its content,
  exactly as with accuracy, damage, and hit points above.
- `modern_armor_stats` makes an armor swap replace its protection: activating
  one suit over another takes the replaced suit's stats off before the new
  suit's apply, and a re-activation of the worn suit applies nothing. The
  recovered activation only ever adds — `assignEquippedItemSlot` overwrites
  the armor slot and `applyItemStatEffects(+1)` runs with no removal — so
  wearing chain armor (15) and then a leather jacket (10) left a permanent 25
  bullet defense with only the jacket equipped, stackable without bound by
  swapping suits. Deactivation was always symmetric and stays untouched.
  Clearing the flag restores the recovered stacking exactly; the gameplay
  oracle drives it cleared, and the campaign oracle's armor activation is the
  recovered case that pinned it.
- `derived_accuracy_stats` (formerly `modern_weapon_balance`'s one surviving
  role) makes the character panel's accuracy point real. The recovered
  `fireWeapon` overwrites the player's accuracy stat with the weapon's
  constant on every shot, so the panel's compounding +10%-of-itself upgrade
  and the Flash/Moonlight adjustments never survived to a roll — the stat
  was display-only. Under the shipped lifecycle the roll and the panel both
  derive from the equipped weapon's data-table base, grown by the same
  +10%-of-itself integer step once per purchased upgrade, plus the
  artifacts' flat −10/+6 (tracked in `artifact_accuracy_delta`), capped at
  100 — always naming the number the next shot rolls. Clearing the flag
  restores the recovered stat lifecycle exactly, overwrite and all. The
  accuracy *values* themselves are the content's definitions, never this
  flag's.
- The Coward hands over an AK-47 when his l5 quest ends, and Parent's
  Battery job no longer falls through into its 500-money shortcut — both
  are `[[dialogue.variants]]` rows in the shipped definitions
  (`coward-shipped`, `parent-shipped`), each retaining its recovered
  unlock/map/trigger completion. The recovered graphs remain installed
  unchanged and are what the raw archive — the oracles' content — plays.
  The AK's 1,000 price and the PDA's 200 are shipped `[[items]]` rows; one
  definitions owner supplies both exchange rendering and the actual debit.
- `modern_reload_flow` refuses a reload on a full magazine, which the
  recovered `reloadWeapon` would spend a magazine item to perform.
- `single_mission_rewards` pays each location's mission reward exactly once
  per campaign, recorded under a `mission-reward-paid-<quest>` flag. The
  recovered `commitMapTravelSelection` pays the reward on **every** map
  open while the map is available — standing at a mission location and
  opening the map repeatedly farmed its experience without bound. The
  strict oracle clears the flag and keeps the recovered farm.
- Refusing Whistler first aid now plays out as the death the campaign
  implies instead of a transaction: the shipped `whistler-shipped` graph
  (a `[[dialogue.variants]]` row) drops the refusal's spoken `give_item
  moonlight`, and the engine stages authored body trigger 30
  (`[[triggers]]`, transfer `[124]`) on his interactive when the refusal
  completes — the artifact is searched off his corpse through the same
  transfer screen as the authored l0 bodies, spent on close like them.
  The 250 money keeps its immediate grant in the refusal itself: money
  never waits on a body, exactly as the spoils classification rules.
  His corpse is *frame-driven*: the live frame names the dead speakers
  (`GameFrame::dead_speakers`, from the campaign facts alone) and the
  presenter holds his placed character on the shared corpse frame,
  pulled 2.2 units toward the entry viewpoint so the flat pose clears
  the wall — the resident scene never rebuilds for a death. His placed character freezes on the shared corpse frame
  (`whistler-dead` scene variant) and a resident scene rebuilds in place.
  The recovered graph keeps its spoken payout and no body trigger; content
  without the definitions row can never stage one. Gates:
  `stalker-engine/tests/whistler_camp.rs` and
  `stalker-present/tests/whistler_death_staging.rs`.
- Choosing to kill Manikovskiy now *shoots him where he sits* — the same
  death Whistler's refusal deals, with the shot heard on the choice
  press. The recovered graph is unchanged (its kill branch already
  records `chose-to-kill-manikovskiy` and the radio unlock); the engine
  stages one of the four authored body triggers 31–34 (`[[triggers]]`,
  one artifact each: Jellyfish, Fireball, Crystal, Moonlight) on his
  interactive, drawn with the seeded session randomness, so his corpse
  carries exactly one artifact through the standard transfer search,
  spent on close. His corpse is frame-driven exactly like Whistler's:
  the presenter poses his placed character on the shared corpse frame
  from `GameFrame::dead_speakers`, with no scene rebuild. Content
  without the definitions rows — the recovered set — keeps the silent
  resolution and no body. As a seated interactive he keeps every
  recovered rule; the conversation's kill choice is the one and only way
  he dies. The engine converts his placed character into a live enemy record
  at his own spot — the ordinary defeat, respawn, and clear machinery own
  him from there — and while the row's recorded flag
  (`chose-to-kill-manikovskiy`) stands, every rebuild of l10 restages
  him, including across the save wire. His death drops exactly one
  artifact from the authored pool `{120, 121, 122, 124}`, drawn with the
  seeded session randomness, waiting on his own corpse through the
  ordinary spoils search and claimed at most once per campaign. The
  recovered kill choice stays a silent flag write with three unchanged
  guards; the raw archive declares no `[[hostiles]]` row. Gates:
  `stalker-engine/tests/manikovskiy_hostility.rs` and
  `stalker-present/tests/manikovskiy_staging.rs`.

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
