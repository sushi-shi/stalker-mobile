# Status

Last updated: 2026-08-28

## Completed

- Removed the hidden `letov` easter egg and repurposed its guitar clip as the
  campaign-end song (2026-08-28). The whole hidden main-menu code and its
  `autumn_camp`/`l1s4` experience are gone: the `letov` menu-text trigger, the
  `letov_easter_egg` presentation latch threaded through both hosts, the
  `stage_autumn_camp` scene staging (and its `AUTUMN_CAMP_*` constants,
  `ResidentLevel::is_autumn_camp`/`autumn_camp_visible`, and
  `apply_resident_scene_policy`), the `death_music` loop and its
  `DeathMusicFinished` game-over (`trigger_death_music_game_over`,
  `show_death_music_game_over`), the Letov monologue (`easter_egg` content
  definitions, `ChromePack::easter_egg_speaker`, `letov_monologue`, and the
  `DialogueChromeState` easter-monologue state), the alternate chrome, and the
  ending-only `MerchantTier::Letov` free-artifact tier (removed from the shipped
  definitions and the tier vocabulary). The formerly-easter-egg guitar clip
  (`menu-easter-egg.wav`, kept under its materialized name) now plays once, in
  place of the menu MIDI, on the main menu the game returns to after the
  campaign is completed: the audio module is `stalker_audio::end_song`, the sink
  op is `SinkOp::StartEndSong`, and `AudioDirector::note_campaign_completed`
  (called by both hosts on `GameEvent::CampaignCompleted`) arms it for the next
  menu edge. Death/game-over returns keep the menu MIDI. The generic primitives
  the autumn camp had driven were removed with it rather than left dormant: the
  `player_weapon_disabled`/`map_disabled` terminal-scene gates (the fire and
  map-arm input checks and the HUD weapon suppression collapse to always-armed)
  and the `counterparty_items_free` free-stock shop flag (every counterparty
  purchase now debits and populates the player strip). The `buying-a-rifle`
  focus test moved to a paid purchase and now lands the cursor on the rifle
  itself (player-strip index 1, after its implicit magazine).

- Preserved the departed location across an ambush retreat (2026-08-26).
  A rolled encounter now parks the origin's section/viewpoint, defeated
  enemies, spent interactive and reward tables, corpse-loot owner, quest
  items, and map availability in a save-backed `EncounterOriginState`.
  Clearing the ambush leaves that snapshot alive until the player's chosen
  continuation lands: returning to the origin consumes and restores it (so
  killed bandits stay killed), while continuing elsewhere discards it and
  performs the ordinary recovered location reset. The standalone ambush
  itself still gets a fresh runtime and campaign-wide gains made during it
  are never rolled back.

- Removed the recoil setting; recoil is now the inverse of aim assist
  (2026-08-25). Recoil has no control of its own: it is on by default and
  turned off by aim assist, because the two are one choice (a player who
  wants the game to help them aim does not want the shot fighting back).
  `GameplayState::recoil_active()` derives `!aim_assist`; the standalone
  `recoil_enabled` config field, `set_recoil_enabled`, the settings-menu
  recoil row, the per-language `recoil` label, and the sixth settings slot
  are all gone (the record is `[sound, vibration, aim assist, auto reload,
  auto pickup]`). `GameConfig::default().aim_assist` flipped to `false` so
  the engine default matches the shipped UI default (aim assist off) and
  yields recoil on; the oracle now states `aim_assist: true` explicitly to
  keep the recovered snap + generous aim box + no-kick camera it always
  wanted (recoil-off is now that same switch). Hosts (wasm/desktop/web)
  drop the recoil parameter from `configure_settings` and shorten the
  persisted settings record by one digit.

- Reworked ambush loot to the rolled reward only (2026-08-25). The six
  standalone rooms (`l17`-`l22`) no longer carry their copied source room's
  spoils — the reward `indices` were dropped from the level sources, so a
  cleared ambush leaves only its separately rolled road reward. That reward
  gained a rare artifact: `[encounters]` now carries `artifact_percent = 1`
  and `artifact_rewards = [120..124]` (jellyfish, fireball, crystal, flash,
  moonlight). The artifact is drawn before the ordinary pool and supersedes
  it, gated on the same `rewards` flag — so the two rewarding roads (camps 1
  and 6) drop a 1% artifact / ~34.7% pool item / ~64.4% nothing, while the
  gauntlet (destination 12) still leaves nothing at all. All data: the
  percentages and both pools live in the definitions, and battery/hollow are
  deliberately excluded from the artifact pool as quest/ending-only. Gates:
  the standalone rooms carry no `indices`, a rewarding road can leave a rare
  artifact drawn from the pool, and the gauntlet never does.

- Consolidated the ambush into one owner (2026-08-25). The playtest's
  "l3s0 → l3s0 encounter" was a frame race across split state: the
  session's `pending_encounter` was activated one frame before the ambush
  room loaded, its clear check read the *departed* level's section-0 kill
  ledger, and a journey out of a cleared room self-cleared the plan and
  plain-reloaded its own origin. The whole plan — room, roster, reward,
  route point, residency — is now one value, `GameplayState::ambush`,
  rolled inside the map-confirm arm and riding the campaign save wire
  whole (the session-side half, the travel-state fraction mirror, and the
  `random_encounter_active` mirror are deleted; `previous_location`'s
  save-wire fix is subsumed). Residency flips inside the location load
  itself, so no phase of an ambush can be judged against a level that is
  not the ambush room. Legacy saves graft a resident `pending_encounter`
  into the plan; a legacy mid-journey plan is dropped and that journey
  completes unambushed. Gates: cleared-vs-fresh origin equivalence over
  seeds (proven to fail against the race), the origin-reload refusal, the
  save-wire round trip, the tutorial-exit and continuation no-roll guards,
  and the legacy graft.

- Made the repository resource-free under CC0 (2026-08-25). Every surviving
  archive, the copied WAV excerpts, and the recovered format fixtures moved to
  the private sibling `stalker-resources` repository, fetched with
  `nix run .#fetch-resources -- <path-or-url>` (`just bootstrap <resources>`
  chains fetch, classify, and catalog); no resource location is baked into
  this repository. Git history was rewritten to purge every copied binary and
  normalize author identity, and a clean-slate clone was proven: wipe →
  bootstrap → `just site-build` → browser smoke and save restore, with an
  identical content fingerprint.

- Gave the campaign's two hard choices real consequences (2026-08-24),
  both as authored data over the one-owner model. **Whistler:** refusing
  him first aid kills him — the shipped `whistler-shipped` variant drops
  the spoken artifact, authored body trigger 30 (`transfer = [124]`) is
  staged on his interactive at the refusal, and the Moonlight is
  searched off his corpse through the standard transfer flow while the
  250 money keeps its immediate grant (money never waits on a body).
  **Manikovskiy:** the kill choice shoots him where he sits — the same
  death, with the shot heard on the choice press. The recovered graph is
  unchanged; the engine stages one of the four authored body triggers
  31–34 (one artifact each: Jellyfish, Fireball, Crystal, Moonlight) by
  seeded roll, so his corpse carries exactly one artifact through the
  standard transfer search. Both corpses are *frame-driven*: the live
  frame names the dead speakers, the presenter poses the placed
  characters on the shared corpse frame pulled toward the entry
  viewpoint, and the resident scene never rebuilds for a death — no
  scene variants, no staleness counters. Alongside: an abandoned conversation
  re-arms its speaker's interactive (the Kobold l16 softlock shape), and
  the dead shipped 104/105 price rows are gone. Gates:
  `manikovskiy_death.rs`, `whistler_camp.rs`, and
  `speaker_death_frames.rs`, each proven able to fail.

- Typed the loose integer constants (2026-08-24), in four phases with no
  behavior or wire change. Open sets became transparent newtypes whose named
  constants keep their recovered spellings: `ItemId(i16)` (the item type,
  distinct from the occurrence's `InventoryItemId`), `TriggerCode(i16)`
  (whose above-126 item pun is now an explicit `ItemId(trigger.0)`
  conversion at the recovered dispatch), and present's `SpriteId(i32)` /
  `CompositeId(i32)` pair, which the similarly shaped drawing calls can no
  longer swap (`item_sprite_id` was in fact a composite id, and is typed as
  one). The closed player-weapon set became a real `WeaponSlot` enum with
  the recovered `i8` as its serde wire; a save carrying any other value is
  rejected as malformed. Raw integers now live only at the parse/serialize
  edges — level TOMLs, save JSON, the JS boundary, the scene crate, and the
  oracle traces — with a wrap/unwrap at each. Text ids stay `usize`, which
  the compiler already separates from the i32 pair; a `TextSlot` newtype
  would add churn without adding separation. Saves, snapshot JSON, and the
  oracle comparisons are bit-identical; the full battery and all oracles
  gate the migration.

- Closed the one-data-owner migration (2026-08-24, phase 7).
  `modern_weapon_balance` is renamed `derived_accuracy_stats` — its one
  surviving meaning, the accuracy-stat lifecycle — and the living contract
  in `BEHAVIORAL_DIFFERENCES.md` now states the rule outright: **no flag
  selects a table or a graph; the content's definitions own the data.** A
  session's game is decided by what it loads — the baked tree
  (`definitions.toml` = `shipped.toml`) or the raw archive (the embedded
  `recovered.toml`) — and `GameConfig` holds only behavior policy. The
  seven phases: generated-locale override fix, combat balance, economy/
  merchants/PDA (deleted `pda_map`), dialogue variants (deleted
  `fixed_parent_quest`), world rules, encounters, description text and the
  easter egg. Forty-six runtime data-modification sites inventoried at the
  start; the survivors are behavior rules and campaign-state conditionals,
  each named in its phase entry below.

- Made the description text own its numbers and the easter egg its verses
  (2026-08-24, migration phase 6, closing the one-data-owner plan's last
  runtime rewrites). The four weapon descriptions carry their shipped
  accuracy/damage digits as authored text — `[[text.overrides]]` rows for
  the carried recovered packs (ru/en/cz, generated from decode, which is
  glyph-exact under shared cells) and catalog edits for be/pl/uk — and
  the draw-time substitution (`weapon_description_stat`,
  `style_weapon_stat_paragraph`, `ChromePack.weapon_specs`) is deleted.
  The ru catalog was updated in step, which the catalog-re-encode drift
  gate demanded. New coherence gate
  (`every_language_describes_the_shipped_numbers`): every language's
  slots 316/326-329 must state `shipped.toml`'s price/accuracy/damage —
  proven to fail against a bumped number. The Letov easter egg's four
  aliases and 23 verse lines moved from `hud.rs` consts into
  `[easter_egg]` definitions surfaced through
  `ChromePack::easter_egg_speaker`; the recovered set has no egg.

- Moved the ambush tables into the definitions (2026-08-24, migration
  phase 5). `[encounters]` in the shipped set owns the chance/promotion/
  reward percentages, the reward list, the six standalone maps, and the
  three per-destination rosters; `encounter.rs` keeps only the route/plan
  types (wire shapes untouched) and the seeded `roll` over that data. The
  recovered set has no `[encounters]` at all, so a JAR session never
  ambushes whatever the `random_encounters` policy says — pinned in the
  road test, which now also asserts the recovered set's absence.

- Moved the world content rules into the definitions (2026-08-24,
  migration phase 4). The l0 body triggers' grant lists (`[[triggers]]`
  27/28), the l9 blocked-stash connection repair
  (`[[world.connection_unlocks]]`), and the l0 turning-tutorial body lock
  (`[[world.interaction_locks]]`) are shipped-set rows; the recovered set
  declares none, so the archive dispatch is untouched. The engine keeps
  one generic arm per rule (data-listed transfers, flag-satisfied
  connection unlocks, cleared-section interaction locks) and lost the
  seven hardcoded location/section consts. New bake gate
  (`every_placed_trigger_is_recovered_known_or_defined`) ties the two
  authored sources together: every trigger the level sources place must
  be recovered-known — including the recovered item-body pun at
  100..=126, which the gate's first run taught — or carry a definitions
  row.

- Made conversation variants data and deleted `fixed_parent_quest`
  (2026-08-24, migration phase 3). `[[dialogue.variants]]` in the shipped
  set maps `coward` and `parent` to their authored graphs; the recovered
  set names none, so the JAR — the oracles' input — plays the recovered
  graphs with no flag. Both the selection and the completion's
  clear-trigger owner derive from the same table
  (`GameData::dialogue_variant`/`dialogue_variant_owner`), replacing two
  hardcoded ID matches; phases stay owned by the recovered speaker.
  `fixed_parent_quest` is deleted and `modern_weapon_balance` sheds its
  last data role — it now gates only the accuracy-stat lifecycle. The
  parent-job and coward-quest session tests select content instead of
  flags, which is the gate: shipped packaging opens the variants, the
  archive opens the recovered graphs.

- Moved the economy into the definitions and deleted `pda_map`
  (2026-08-24, migration phase 2). Item prices, PDA admission
  (`carryable`), per-tier merchant stock, and the secret-trader promotion
  are authored rows in both definition sets; the engine keeps only the
  campaign question a promotion names (`coffee-quest-complete` →
  `secret_trader_unlocked`) and one generic rule — a stock row whose type
  the player owns as permanent kit is dropped at open
  (`items::permanent_kit_type_owned`), which is what retires a bought
  PDA's trader row. Deleted: `item_price`, `balanced_item_price`,
  `merchant_stock` and its five const lists, `ALL_ARTIFACTS`, and the
  whole `pda_map` flag (config, session, state, oracle). The trade
  readout prices from `ChromePack.item_price`, captured from the same
  definitions the session debits. Tests asserting shipped data over
  archive bytes now compose our own packaging
  (`jar_members` + the shipped member); the JAR alone is the recovered
  game, pinned by `the_content_decides_whether_the_pda_exists`.

- Made authored definitions the one owner of combat data (2026-08-24,
  migration phase 1 of the approved plan; phase 0 shipped the
  generated-locale text-override fix beside it). Two repository TOMLs —
  `crates/stalker-content/definitions/recovered.toml` (the recovered N70
  data, one-shot combat stated as damage 1 vs hit points 1) and
  `shipped.toml` (the game we ship; editing it is how balance changes) —
  are the only owners of weapon accuracy/damage/recoil and enemy
  hit-point/kill-experience tables. The tree's `definitions.toml` member is
  the sole discriminator: the bake writes the shipped source, a raw JAR
  (museum/oracle input) synthesizes the recovered set at import, and the
  engine reads one `GameData` installed into `GameplayState` like the rig
  (serde-skip, session-installed, never in the save wire). Deleted from
  `items.rs`: `SHIPPED_WEAPON_BALANCE`, `weapon_fire_accuracy`,
  `rebalanced_weapon_accuracy`, `weapon_damage`, `weapon_recoil_pattern`,
  `SHIPPED_ENEMY_HIT_POINTS`, `enemy_hit_points`, `kill_experience`,
  `SHIPPED_KILL_EXPERIENCE`, `shipped_kill_experience`; the fire path's
  damage/hit-point and kill-experience flag branches are gone
  (`modern_weapon_balance` keeps only its accuracy-lifecycle behavior
  role), and `ChromePack.weapon_specs` feeds the description substitution
  from the same owner. Gates: literal pins of both sets
  (`data.rs`), the discriminator test
  (`the_definitions_member_selects_the_shipped_game_and_its_absence_the_recovered`
  — tree → shipped, JAR → recovered, stripped member → recovered,
  malformed member → refused import), and the gameplay oracle green with
  recovered data arriving via the JAR import instead of a cleared flag.

- Paid experience for every kill and typed the enemy archetypes
  (2026-08-24). The recovered kill-experience switch pays nothing for the
  Groza/Enfield bandits and the AK military; the shipped table
  (`items::SHIPPED_KILL_EXPERIENCE`) is authored outright per archetype —
  this build owns its balance, it does not patch the recovered switch —
  and sits behind `modern_weapon_balance` beside the damage and hit-point
  tables, with the recovered zeros kept for the strict policy and the
  oracle. The closed 13-variant set became the `items::EnemyArchetype`
  enum (recovered `i8` wire via serde, malformed records rejected):
  `EncounterState::variants`, the ambush rosters, and every archetype
  table (`kill_experience`, `enemy_hit_points`, `enemy_weapon_type` — all
  total now) carry the enum, with raw bytes only at the scene-record
  boundary. Pinned by
  `the_shipped_balance_pays_experience_for_every_defeated_enemy`. The
  draft-locale FTL headers also lost their stale `locales.rs` pointers
  (completeness gates live in `localization.rs`, letterforms come from the
  per-language font cut in `fonts.rs`), the change-log bullet now says
  "minimap", and the play page's left column is pinned to the frame width
  so a long events readout cannot shove the change log around.

- Let the animated light complete its sweep (2026-08-24). A playtest caught
  the l4s5 rotating light skipping the last step of its revolution; the
  cause is the recovered clock, `simulationTimeMillis & 1000` — a bitwise
  AND, not a modulo — whose clip climbs with jitter (segment order
  0,1,0,1,2,1,2,3,…,9,8,9,0,9 per period), never reaches clip 992..1000,
  and folds the 1000 reading to 0 mid-cycle, flashing the start pose. This
  hits every animated light on every level. The shipped scene now drives
  the one animated placement on the linear world clock and lets the
  channel's LOOP repeat mode wrap it; the last-animated-placement-only rule
  is unchanged, and the strict transliteration keeps the recovered mask.
  The compose gate now walks one period and asserts one ordered pass across
  all ten keyframe segments — proven to fail against the masked clock.

- Closed the campaign-oracle armor red (2026-08-24). The divergence was the
  recovered armor-swap lifecycle: activation only ever adds stats (the slot
  assignment overwrites, nothing removes the replaced suit's protection), so
  chain-then-leather left bullet defense 25 with only the jacket worn — the
  exact trace both routes failed on. The shipped replace-on-swap rule is now
  the `modern_armor_stats` policy flag (on by default; the oracle clears it
  to drive the recovered stacking). Pinned both ways by
  `an_armor_swap_replaces_stats_only_under_the_shipped_policy`. Note the two
  campaign routes are `#[ignore]`-gated for speed — `cargo test -p
  stalker-gameplay-oracle --test n70_campaign_oracle -- --ignored` is the
  invocation that actually runs them.

- Made the post-ambush map two-directional (2026-08-24). The reopened map
  still preselects the interrupted destination; confirming the origin now
  starts a real journey back from the fractional dot instead of the
  recovered map close, which stranded the player in the standalone ambush
  room. The retreat's mid-route start point already suppresses a second
  ambush, and a zero-length journey (the recovered reload-in-place
  confirmation) can no longer roll one either. Recovered behavior is
  untouched where no override pixel exists — the oracle clears
  `random_encounters`, the only source of one. Pinned by
  `confirming_the_origin_after_an_ambush_travels_back_instead_of_closing`.

- Put every inventory strip on its artwork's own grid (2026-08-24). A
  playtest caught the trade screen's player strip painting icons two pixels
  below the painted grid, over its bottom line and into the bezel: the
  recovered `initializeSharedWidgets` adds two pixels to the player strip's
  top, which matches the equipment background's art (its grid is authored
  two pixels below the shared `INVENTORY_PANEL` anchors) but not the
  trade/transfer panels (theirs sit exactly on the anchors). The shared
  carousel widget now takes a `StripGrid` — anchor parts plus the painted
  grid's displacement in that screen's art — so items, the selection
  outline, and the viewport clip all derive from one authoritative origin
  per screen. The `strip_grid_alignment` gate renders equipment, trade, and
  transfer over the real JAR, finds the painted grid lines in the art, and
  asserts icons stay inside the two-row band and the focused outline closes
  on the band's edge rows; it was proven to fail against both the old
  exchange offset and a broken equipment offset before being trusted.

- Made the first PDA shipped permanent kit (2026-08-24, refined to
  per-occurrence). `items::permanent_kit_occurrence` backs every guard —
  the recovered pistol refusals, the slot removal, and the trade sell
  list — and protects exactly the first-acquired PDA occurrence
  (`items::protected_pda`, the lowest occurrence ID). Spare PDAs are
  ordinary tradable goods. Merchants offer the PDA only while the player
  carries none — the l0s0-body safety net stays, but a purchase makes the
  bought PDA the protected occurrence, which nothing can remove, so the
  trader row disappears for good (`offer_pda` at the merchant dispatch).
  The equipment soft key for the PDA reads "use" (it opens the map),
  classified beside the medkits in `items::inventory_slot_action`. The
  recovered first-match removal scan simply passes over the protected
  occurrence. Pinned by
  `the_first_pda_is_permanent_kit_and_spares_are_ordinary` and
  `merchants_offer_the_pda_only_until_one_is_owned`.

- Trimmed the shipped key map and menu (2026-08-24). The H, B, and M
  aliases are gone (T heals, X returns through the door, E is the right
  soft key; the recovered digit and F1/F2 aliases stay); Z now appears on
  the Help page as the PDA-map key in all six languages; and the recovered
  "Play more games" and "Exit" rows left the main menu along with their
  whole host action plumbing — a web page has nowhere to exit to, and the
  2007 portal is gone.

- Fixed the camera jumping to a random direction on pointer-lock entry
  (2026-08-24). The reliable reproduction was pressing FIRE while the right
  button was held: `pointerLockElement` flips before `pointerlockchange`
  runs, so the report carrying the cursor-to-origin jump could slip past
  the flag the event armed. The play page now detects the transition on
  the report stream itself — the first report under a fresh lock is always
  dropped — and discards any >600 px outlier report as the same artefact
  wherever it lands. The Playwright mouse test steers with 500 px reports,
  deliberately inside the gate.

- Excluded origin-copied rooms from encounter rolls (2026-08-24). An ambush
  could previously wear a room copied from the level the player had just
  left, which read as two of the same level. `encounter::roll` now takes
  the journey's origin and filters the pool by `map_location`; the
  destination needs no filter because the three ambushed roads end at
  locations that source no pool room. Pinned in `whistler_camp.rs` for an
  origin that sources a copy, a neutral origin, and the gauntlet.

- Completed the Help page's binding list and gave the desktop the
  fullscreen key (2026-08-24). Help now lists `f / f11` beside the eight
  recovered rows, with a translated description in all six languages, and
  the native host toggles borderless fullscreen on the same keys the
  browser page already handled — both routes keep the chrome's fullscreen
  state in sync.

- Made the accuracy upgrade real under the shipped balance (2026-08-24).
  The recovered `fireWeapon` overwrote the player's accuracy stat with the
  weapon constant on every shot, so the character panel's compounding
  +10%-of-itself upgrade and the Flash/Moonlight artifact adjustments never
  reached a roll. Shipped play now derives effective accuracy from the
  equipped weapon's table base through the upgrade count (same integer
  step, multiplicative) plus the artifacts' flat deltas, capped at 100; the
  roll and the panel share the derivation, which refreshes on upgrade,
  switch, artifact change and policy install. The recovered lifecycle stays
  behind the cleared `modern_weapon_balance` flag and its pinned test.

- Added l13s0 to the random-encounter pool (2026-08-24). `l22` is its
  standalone one-section copy (l13 is already connectionless, so the copy is
  verbatim plus provenance comment), registered exactly like l17-l21:
  `SHIPPED_LEVEL_SOURCES`, `ENCOUNTER_MAPS` (map location 13), the
  independence gate in `level_sources.rs`, and the pool pin in
  `whistler_camp.rs`.

- Repaired the transition walk's footstep pulse and effect voices
  (2026-08-24). The recovered `legMillis % 800 < 100` window refired on
  every frame it contained — one pulse at ~10 fps, a burst of restarts at a
  modern frame rate — and is now edge-latched per window
  (`TransitionState::last_footstep_pulse`). In the sinks, each effect track
  owns at most one overlay voice: a retrigger rewinds it instead of
  stacking a phasing copy.

- Unified shipped loot into the one corpse path (2026-08-24). Winning any
  room — campaign or ambush — grants no ordinary item by itself, whatever
  the carry weight: quest keys, money, the map unlock and the radio flag are
  granted at the clear (never searchable), the remaining real items stay in
  the per-section `clear_reward_items` table, and a randomly chosen fallen
  enemy becomes the searchable body. The body is a genuine interactive row
  (`SEARCH_SECTION_SPOILS`) sharing the l0s0 body's select cursor, dispatch
  and transfer screen; closing returns leftovers to the table, an emptied
  body retires the row, and the ambush's rolled road reward joins the same
  table through the same classification. A new `auto_pickup` setting (off by
  default, persisted with the profile record in both hosts) grants the items
  directly with notifications instead. The recovered
  `awardLevelCompletionItems` grant survives behind the oracle-cleared
  `corpse_clear_rewards` policy. Gates: engine unit tests for both policies
  and the auto-pickup opt-in, the n70 gameplay oracle, content language
  tree, play-export, present, desktop suites.

- Shipped overlapping one-shot audio (2026-08-24,
  `AudioDirector::overlapping_effects`, on by default). Effects no longer
  cancel each other: each plays as its own voice through a new
  `SinkOp::StartEffect`, mixed alongside the channel in both sinks (native
  mixer voices, WebAudio overlay sources). Each track owns at most one
  voice — a retrigger rewinds it, keeping the recovered walk-cycle restart
  instead of layering phasing copies — while different tracks sound
  together. The menu channel keeps the recovered stop-then-start edge and
  explicit stops silence every voice. The recovered single-channel
  interruption remains pinned behind the cleared flag, and the menu-audio
  oracle is unaffected because its route plays no gameplay effect. Gates:
  director policy tests, the native cross-track/retrigger sample test, the
  menu-audio oracle, native play.

- Added a fullscreen keyboard binding to the play page (2026-08-24). F or F11
  toggles the game frame's element fullscreen with no page chrome. The
  binding sits after the shared menu/chrome key routing (so letov typing and
  chrome keys keep priority — the letov code contains no F, and `chrome_input`
  ignores both codes), and it drives the same host `setFullscreen` owner as
  the recovered settings entry, so the shared chrome always learns the real
  outcome of the request. F11 is preventDefault-ed so the browser's window
  fullscreen cannot race the frame's.

- Corrected numeric prose in item descriptions (2026-08-23). The SSP-99's
  "almost 100%" protection sentence and the Groza's "70 percent unified with
  the AKM" sentence now stay in the regular face; only the following authored
  stat, price and weight values use the numeric highlight face.

- Added the requested Shadow of Chernobyl hazard audio (2026-08-23). The
  installed Steam archives supplied the original
  `sounds/anomaly/buzz_idle.ogg` and
  `sounds/detectors/geiger_click3.ogg`; their source hashes and deterministic
  PCM derivatives are owned by `stalker-audio`. The sound follows the shipped
  room content: a room containing the authored `GreenAcid1` anomaly object
  hisses and never clicks; a recovered damage-class room without that object
  is radiation and only clicks (class 0 once per second, stronger classes
  twice per second). Environment audio has its own mixer and WebAudio sources,
  so weapon/reload effects do not interrupt it, and the sound setting, focus
  loss and leaving the room stop it as one layer. The browser exporter emits
  compact Ogg derivatives from the same shared PCM. Gates: hazard
  decoder/director/mixer tests, the l5s2-anomaly/l5s5-radiation content test,
  WASM compilation and the browser audio-buffer check.

- Repaired Parent's l7 Battery quest in shipped play (2026-08-23). Asking
  where the Battery is now always opens l7 and keeps the player's money,
  while the explicit coffee-machine answer remains the 500-cost shortcut to
  l9. Production selects a `parent-shipped` content graph whose phases remain
  owned by the recovered `parent` save field; the recovered graph and its
  same-press fallthrough remain unchanged behind the oracle-cleared
  `fixed_parent_quest` policy.

- Made the modern game's levels repository-owned source (2026-08-23).
  `crates/stalker-content/levels/l0.toml` through `l21.toml` are the authority:
  sections, viewpoints, transition paths, scenery, lights, oriented props,
  interactives, enemies, indices and links are named records, while fixed
  point and unknown values remain exact stored integers. `stalker-play-export`
  compiles and copies those sources; it no longer mutates archive levels. The
  N70 archive remains untouched evidence for the museum, transliteration and
  oracles. Fifteen campaign sources still compile byte-for-byte to N70; `l0`
  differs only by its PDA trigger and appended turning-tutorial body, while
  `l2` differs only by the rightmost l2s2 mercenary. The added body's torso is
  hidden behind the opening-room rocks while one hand remains visible; its
  final placement is two logical screen pixels farther left. The
  recovered l0s0 exit path and camera are unchanged. The body has no
  live interaction target until both l0s1 bandits are dead; l0s1 remains
  mandatory and combat locked, and the player may then return for the jacket
  and anti-radiation complex or leave immediately. `l17` through `l22` are
  independent one-section encounter maps copied respectively from l0s1,
  l3s0, l8s0, l10s7 and l7s9. Gates:
  `stalker-content`'s level-source unit tests and
  `stalker-play-export/tests/level_sources.rs`.

- Restored the l5 Coward quest as the owner of its AKM reward (2026-08-23).
  The reward had been attached to a generic engine hook that ran whenever a
  Coward dialogue happened to finish. The shipped content now has an explicit
  `coward-shipped` quest graph: it retains the recovered l5 sequence (unlock
  l6, raise the map, spend Coward's trigger, return to play) and adds the AK
  at that sequence's terminal node. The recovered `coward` graph remains
  unchanged for the dialogue and gameplay oracles. An end-to-end l5 test aims
  at the actual section-10 trigger and proves both policies.

- Unified money, non-counter pickup and character-level notifications
  (2026-08-23). The engine already reported each ordinary item landing in the
  inventory, but the HUD held only one item for the frame: completion loot
  arriving together could overwrite the green military medkit before either
  was painted. Money, items and level increases now share one right-side FIFO,
  one lifetime and a short separating beat, so two identical medkits read as
  two events. Purchases and corpse/trader transfer-screen takes remain
  deliberately quiet because the exchange screen already shows them. Level
  loads have no name announcement, so standalone encounter levels cannot
  inherit an arrival label from the campaign room they copied.

- Moved random-encounter selection onto the journey itself (2026-08-23). A
  route rolls once at departure, and a successful roll also chooses a fraction
  strictly between its start and destination markers. The world-map dot moves
  normally until that point, where the standalone encounter loads. Clearing
  it restores map travel at the same interpolated dot and preselects the
  interrupted destination. Completion now derives that dot again from the
  stored origin, destination and fraction, fixing the old fallback to the
  journey's starting marker. The player confirms the continuation, whose first
  leg is protected from another encounter. Connectionless maps including
  `l21s0` therefore cannot softlock. Both l0-to-l1 departures are explicitly
  encounter-free: leaving directly from mandatory l0s1 or returning through
  l0s0 cannot insert a second fight. Encounter combat ignores the
  borrowed route origin's campaign-room clear bit, so its enemies remain
  targetable. After the final enemy finishes falling, that enemy's rendered
  corpse becomes searchable. It holds every item from the copied room's
  guaranteed clear-reward array plus the separately rolled encounter reward;
  winning neither grants the items nor opens the transfer screen. The player
  must aim at the body and use it, exactly like the l0s0 PDA/medkit corpse. A
  weight-refused item remains on the body, closing it leaves the remaining
  contents searchable, and the player can move carried items into it to make
  room. The additional reward remains a 35% roll on the roads to l1 and l6,
  with no additional roll on the road to l12. Strict oracle policy retains
  the recovered destructive transfer behavior.

- Set the shipped AK-47/AKM buy price to 1,000 and made price ownership
  consistent (2026-08-23). Recovered item prices and the two shipped overrides
  (AK 1,000, PDA 200) currently live in `stalker-engine/src/items.rs`, not an
  external configuration file. Both the transaction debit and the exchange
  readout now consume `balanced_item_price`; previously the readout bypassed
  the shipped override and called the recovered table directly.

- Deleted the combat test map and left one way into the game (2026-08-23).
  `tools/stalker-testkit`, its ten-room replacement `l0`, the `?content=` web
  tree selector and its armed fixture save are gone. The browser always loads
  the shipped play manifest. Native `--play` likewise requires the exported
  `--content` tree; `--jar` remains an inspection/reconstruction input and is
  rejected as playable content.

- Kept the museum build lens on direct-link-only exhibits (2026-08-23). A
  Mascot model can be opened under a phone filter that did not ship it. That
  exceptional page no longer relabels itself "all builds" or walks the whole
  corpus: Previous/Next project to the nearest stops in the selected phone's
  index order and keep the build parameter. The browser gate opens a
  Sony-Ericsson-only Fire1 model under the N70 lens and follows it back into
  the N70 walk.

- Gave the PDA its description and fixed its screen (2026-08-23). The
  description is authored into text slot 316 — blank in every surviving build
  — through the same language-tree override mechanism every other correction
  uses, in the recovered layout: prose, then `Цена: 200.`, then `Вес: 0,3.`,
  with the two value rows registered as numeric so they highlight like every
  other item's. The screen's pan was accumulating an offset the picture could
  not honour, so panning past an edge did nothing visible and then took as
  many presses back before it moved again; the clamp now lives at the pan
  itself, against the map's own bounds plus half a window of overscroll, and
  the map starts immediately under the title band so the frame's inner top
  rail no longer crosses above it. `Z` now opens that screen directly from
  play when the PDA is carried and does nothing without it. Gates:
  `stalker-present`'s `pda` and chrome-flow unit tests, the browser shortcut
  test, and the language-tree manifests.

- Dropped one exhibit (2026-08-22). `Lights.m3g` is no longer an exhibit: a
  model whose whole node table is
  lights is a table of numbers that `docs/FORMATS.md` already carries, and the
  rooms placing those lights show what they do. The payload keeps its catalog
  entry and provenance.

- Balanced the four weapons against per-archetype hit points (2026-08-23).
  One weapon table now owns accuracy/damage: Fort-12 45/1, AK-47 35/3, Groza
  60/2 and L85 85/2. One 13-entry enemy table owns HP by exact recovered
  archetype: `[1,2,2,3,3,4,4,2,3,3,4,5,6]`. The inventory screen retains all
  six languages' authored weapon prose and labels but replaces the obsolete
  accuracy and damage numerals from that same live table, preventing combat
  and descriptions from drifting apart. The AK's recoil pattern kicks hardest
  to match. The blood billboard is drawn on every landed shot rather than only
  on a kill, which was complete only while a landed shot *was* a kill. All of
  it sits behind the `modern_weapon_balance` `GameConfig` flag (renamed from
  `faction_enemy_toughness`, which no longer describes what it gates) that the
  gameplay oracle clears. The campaign build also promotes
  the rightmost l2s2 enemy — the shooter behind the fence — from bandit to
  mercenary archetype 6, so the level closes on something dangerous; the
  museum's archival construction keeps the authored three bandits. Gates:
  `stalker-engine/tests/whistler_camp.rs` (hit points, the accuracy/damage
  trade, and the source-authored mercenary) and `stalker-present`'s live
  weapon-description regression.

- Made the museum index the museum's one ordering (2026-08-22). The index grid
  and the exhibits' Previous/Next used to be built separately — the grid by
  shelf, the walk by raw resource order — and disagreed: the m3g-node shelf
  lists three weapon meshes then three reconstructed effects, while the walk
  stepped from the last weapon straight into the sound files and reached the
  effects elsewhere entirely. `museumShelves` in `web/src/lib/catalog.ts` now
  owns the shelves, `museumWalk` flattens them into stops, and each exhibit
  page carries only the stops it hosts plus where each one leads (per build
  lens). One card is one stop, so a weapon mesh, a G2D panel and an effect are
  visited exactly where the index lists them. This removed the per-page
  synthetic-node stepping, its duplicate inside the warm-cache walk, and the
  `?node=last` hint they needed.
  An effect texture is now two cards of one payload, as the index always
  listed it: `sfire1.png` opens as the plain image on the image shelf, and
  `?node=effect` opens the reconstructed crossed sprites on the m3g-node
  shelf; the renderer never starts for a visitor looking at the texture.
  Weapon-node exhibits also keep a loading cover — the node's own
  `snapshot-weapon-<id>.png` rather than the composed-character snapshot they
  used to discard — so entering one no longer flashes a blank canvas. Gates:
  `museum.ui.spec.ts` "the walk follows the museum index's own shelf order"
  and "an effect texture opens as its own png and as the reconstructed
  effect".

- Added three accepted gameplay/presentation changes (2026-08-22). The
  scripted third-person walk now wears the equipped suit's faction body — the
  chain armour jacket is bandit gear, the mercenary overalls are the killers',
  every other suit and the unarmored walk keep the stalker body — carried as
  per-component armor selectors so no primitive needs a default path. The
  paused world draws a localized title centered in the recovered amber
  highlight face. The pistol must be reloaded once its clip empties
  (its ammunition stays infinite) — a shipped divergence behind the
  `modern_reload_flow` `GameConfig` flag the gameplay oracle clears, whose
  ammunition traces confirm the reference comparison is unaffected. Auto
  reload, where pulling the trigger on an empty magazine works the action,
  is instead a player setting defaulting off; it, the aim snap, and the
  recovered weapon recoil now live in a Gameplay subwindow of the settings
  screen, which keeps either list inside the recovered content window without
  a scrolling viewport.

- Ported the recovered weapon recoil camera (2026-08-22). Firing ramps
  `(6 * elapsed) / 200` degrees onto the camera pitch and off its yaw, peaking
  at three degrees at 100 ms and releasing at 200 ms; it had never been
  implemented, and the presentation's recoil latch only kept the muzzle flash
  alive. The recovered ten-frame-rate gate is deliberately dropped. Retired
  the two gameplay-oracle comparisons the shipped inventory/equipment/armour
  rules have outgrown (`#[ignore]`d with the reason in the harness), leaving
  the other sixteen subsystem comparisons live; the workspace suite is green. Gates: the driver's armor-selection test, the `n70_inspection`
  variant-coverage test, the `n70_chrome` paused-title pixel test, and the
  engine's pistol policy test.

- Added the accepted Whistler-retirement staging (2026-08-22). Once Whistler
  was rescued and Parent's coffee quest is complete, the campaign level
  construction (`LevelWorld::build_for_campaign`) appends one interactive to
  l1s0: Whistler seated at the fire with his recovered l4 body object and
  speaker trigger, opening the modern one-line `whistler-camp` dialogue
  ("Go away, stalker.", localized through the language tree across all six
  languages). Recovered interactive indices never move, saves written before
  the staging reconcile their trigger tables on restore, and the museum's
  inspection construction stays authored. Gates:
  `stalker-engine/tests/whistler_camp.rs`, the `n70_inspection` bundle test,
  and the `n70_chrome` dismissal render test; the policy is recorded in
  `docs/BEHAVIORAL_DIFFERENCES.md`.

- Narrowed the shared ECS and GPU dependency features to the behavior each
  target actually uses (2026-08-21). `stalker-engine` now requests only
  `bevy_ecs`'s `std` feature, so the browser game no longer inherits reflection,
  executor, or backtrace support from Bevy's defaults. `stalker-gpu` now owns
  the platform policy for wgpu: WebGPU plus WebGL on WASM, Vulkan plus GLES on
  Linux and other Unix targets, DX12 on Windows, and Metal on Apple targets.
  Direct renderer clients disable wgpu defaults and inherit that shared policy;
  the WASM graph contains neither native graphics backends nor `bevy_reflect`.

- Upgraded all project-owned TOML consumers from workspace `toml` 0.8 to 1.1
  (2026-08-21). Content definitions, language manifests, dialogue ledgers, and
  gameplay coverage ledgers round-trip and validate unchanged. The resolved
  graph no longer contains `toml` 0.8, `toml_edit` 0.22, `toml_datetime` 0.6,
  `serde_spanned` 0.6, or `winnow` 0.7; it shares the 1.1/1.0 families already
  present under current derive tooling.

- Moved the canonical Rust AST audit from `syn` 2 to workspace `syn` 3
  (2026-08-21). Its live 458-body/1,350-declaration audit output remains
  unchanged. `syn` 2 is no longer project-owned by the audit tool, although it
  remains transitively required by current Bevy, wasm-bindgen, bytemuck, and
  platform derive crates, so the resolved package family cannot yet disappear.

- Aligned every project-owned math dependency on workspace `glam` 0.32
  (2026-08-21), matching Bevy 0.19's existing version and removing the complete
  0.30 package family from the resolved graph. Desktop, WASM, scene,
  presentation, GPU, and reference-renderer crates now inherit one workspace
  pin instead of carrying six independently drifting declarations.

- Closed the Sony character port's floating-head seam (2026-08-21). The shared
  Mascot-to-M3G conversion lowers only the two authored head bones by two
  source fixed-point units, leaving all other body bones, action channels, and
  one-bone weapons untouched. Every enemy and scripted third-person player
  using that port now receives the same correction; three fixed CPU walk poses
  guard its silhouette and the live renderer keeps recovered back-face culling.

- Added localized pause-menu confirmations for destructive save actions
  (2026-08-21). Loading a slot or returning to the main menu now warns that
  unsaved progress will be lost, while saving over an existing slot warns that
  the previous save will be replaced. Either dialog can return to the exact
  pause-menu row. A successfully saved pause-menu visit suppresses only its
  later load/main-menu warning; opening the menu again starts a fresh guard.

- Restored the horizontal three-by-two-cell armor presentation in every
  carried-item carousel (2026-08-21). The shared inventory/trade/search
  renderer quarter-turns and centers all six suit sprites while the distinct
  equipped-body slot keeps its authored upright portrait. Selector geometry
  remains anchored to the same eight-pixel grid as weapons and supplies.

- Made the modern inventory sort total across every item type (2026-08-21).
  Equipped occurrences remain first in loadout order; the remainder now uses
  one shared category-plus-raw-type key for weapons, all six armors, all seven
  artifacts, consumables, and all magazine types. The only deliberate subtype
  exception is the stronger military first-aid kit preceding the field kit.

- Removed the last equipment-only carousel rendering branch (2026-08-21).
  Equipment, corpse search, and merchant strips now use the same item clip,
  grid placement, and selected-tile outline code; equipment-slot artwork is a
  separate overlay rather than a second carousel implementation.

- Re-exported both browser menu themes at constrained 48-kbit Opus
  (2026-08-21). The former 12-kbit derivatives introduced audible warble into
  the synthesized sustained harmonics even though the shared asynchronous
  WebAudio path itself was healthy. Both themes remain boot-priority assets,
  totaling under 285 KiB.

- Removed the obsolete browser-audio deferral queue (2026-08-21). Menu music
  now reaches the asynchronous preprocessed-Ogg sink directly from the trusted
  sound-confirm input, so the WebAudio source cannot be lost between a boot
  menu and the completed game handoff. No MIDI synthesis or sample expansion
  returned to the UI thread. Browser coverage now distinguishes a decoded
  buffer from a live menu source node and proves every short track is ready
  before gameplay, with the long ending track joining after background load.

- Made inventory actions and merchant sales occurrence-safe (2026-08-21).
  Medkits and anti-radiation medicine now show a localized `Use` action;
  magazines and a second occurrence of an already equipped artifact show the
  regular gray `Take` prompt and Fire cannot bypass that state. The equipment
  carousel and engine ask one shared action resolver. Sorting retains the
  selected occurrence, keeps equipped gear in rifle/pistol/armor/artifact slot
  order, places military first aid ahead of field first aid, and orders the
  three magazine types. Shipped play now initializes one sellable
  occurrence-ID list when trade opens: equipped items never enter it,
  successful purchases append to its end, and sales remove exactly their
  selected ID. Selling an unequipped duplicate artifact therefore cannot
  unequip or expose the copy on the player. The strict oracle configuration
  retains the recovered on-demand carousel and first-type-match sale path.

- Combined standalone museum model and texture choices into one recovered
  model/material selector (2026-08-21). Each row is now a valid payload and
  atlas pair labelled by renderer lineage, texture dimensions, and source
  builds. Choosing another atlas for the current payload remains an immediate
  GPU-resident bind-group swap with no loading state or camera movement;
  choosing Z1 versus either Mascot MBAC payload retains the same camera through
  the existing in-site navigation path. The old independent controls are gone,
  so they can no longer display model and texture provenance from conflicting
  builds. M3G weapon-node rows are deduplicated by the payloads bound to that
  node: the low-tier `16×16` and `1×1` `null.png` files are byte-distinct
  solid-black character-body placeholders, but both weapon choices bind the
  same `128×128` `texobj2.png`, so the museum presents them as one recovered
  choice while retaining their combined build provenance. The genuinely
  different `256×256` weapon atlas remains separate.

- Kept modern campaign money in one signed 32-bit owner (2026-08-20).
  Native/WASM pickups, dialogue rewards, shop credits, and shop debits now all
  use the existing `i32` balance instead of letting the two item paths narrow
  it back to retail Java's signed `short`. Balances therefore cross 32,767
  without becoming negative and JSON saves round-trip those larger values.
  The named Java source and strict transliteration retain the original 16-bit
  behavior as preservation specifications.

- Gave every carried occurrence a stable `u32` identity (2026-08-21) while
  retaining the recovered `short` item type as separate balance/content data.
  The campaign's ordered `Vec<InventoryItem>` remains the single inventory
  owner; equipment slots now reference instance IDs, and presentation, trade,
  activation, deactivation, and sorting share one occurrence projection.
  Duplicate artifacts therefore remain separately sellable but a second copy
  of an already equipped artifact cannot occupy another slot or stack stats.
  Equipped occurrences stay at the beginning of modern inventory, and S
  stable-sorts the rest as weapons, armor, artifacts, first aid,
  anti-radiation medicine, then ammunition. Legacy numeric-array saves are
  assigned occurrence IDs and have their old type-based equipment references
  resolved during restore. The strict oracle still compares the recovered raw
  item-type order with modern ordering disabled.

- Made the `autumn_camp` free artifact merchant buy-only (2026-08-21).
  Unlimited stock remains free and non-depleting, but the player-side sale
  carousel is absent, closing the free-purchase/half-price resale loop and
  removing the stale identical icon that made the last artifact appear
  infinitely sellable.

- Unified inventory item placement across carried-item carousels and equipped
  slots (2026-08-20). Every carried-item context now calls one carousel widget:
  icons share the authored player-row Y origin and use their complete
  grid-cell span, while equipped items use the paired slot/outline anchors
  authored into the panel. Equipped sprites remain centered in their slots;
  carousel sprites no longer acquire item-height-dependent Y coordinates.
  Every carried-item
  selector follows that same complete grid-cell footprint: a three-cell
  weapon and quarter-turned jacket receive a three-by-two-cell outline.
  The plain inventory no longer owns a copied item-render loop or a copied
  panel-anchor constructor: inventory, trade, and transfer all create their
  strips through `ItemCarouselChrome::from_panel_parts`. Scrolling now excludes
  the panel's terminal right-edge grid line from its usable width. Long carried
  lists therefore retain the same eight-pixel phase as trade and equipped slots
  instead of shifting one pixel at the tail. The equipped-slot highlight now
  also uses the carousel's shared inclusive-rectangle extent rule: its authored
  24-by-16 slot is no longer painted as a unique 25-by-17 rectangle.

- Audited numeric styling across every item-description row in the Russian,
  Ukrainian, Belarusian, and Polish packs (2026-08-20). Digits inside the
  recovered weapon and suit identifiers AKS-74U, OC-14, L85S, SSP-99, Fort 12,
  and AK-47 now remain ordinary title/prose text, while quantities and actual
  statistics retain the highlight face. The same audit restored the final
  weight values that the Groza and Enfield descriptions had accidentally left
  outside the styled ranges. A follow-up unit pass treats both Latin `kg` and
  Cyrillic `кг` as part of their highlighted values (with or without a space),
  including every generated equipment, trade, and character weight readout;
  the current/maximum slash remains regular punctuation. The same dedicated
  suffix pass covers the authored `9mm`/`9мм` quantity and the generated shop
  price's currency sign, while units inside stat labels remain regular copy.

- Aligned every inventory and exchange carousel to the panel artwork's
  eight-pixel grid (2026-08-20). Each sprite now reserves a whole-cell span,
  is centered horizontally inside that span, shares one authored row origin,
  and scrolls/outlines by the same derived metric. Mixed-width and mixed-height
  items therefore cannot progressively drift between grid lines. The
  equipment strip also retains its horizontal
  boundary while restoring the recovered full-height drawing behavior; item
  bottoms are no longer clipped and the tail still cannot leak past the right
  edge.

- Unified the live section-transition pose under `stalker-engine`
  (2026-08-20). `GameplayState::scene_pose` now derives the camera and detached
  third-person player together from one two-leg path calculation, and
  `stalker-present` only converts the recovered up-positive pitch to the
  renderer convention. This also fixes third-person locations: the original
  always turns `activeCamera` during the first 500 ms even though the later
  legs move `thirdPersonPlayerGroup`; the earlier presentation branch skipped
  that turn and incorrectly retained free-aim pitch. The existing production-
  path unit coverage now checks both the shared camera prefix and the detached
  actor walk; no new reference oracle or rendering path was added.

- Corrected first-class M3G-effect and build-lens navigation (2026-08-20).
  Fire and glare texture resources are container-only navigation identities, so
  a build walk now visits each reconstructed `Fire1`, `LampGlare1`, or
  `RedGlare` effect once instead of inserting its raw texture as an extra stop.
  Ordinary resources now also receive the computed build-scoped Previous/Next
  URLs; the earlier synthetic-node refactor updated those URLs only when the
  current resource had children, which made an N70 walk fall back to all builds.

- Removed renderer-startup interruptions between museum exhibits (2026-08-20).
  Previous/Next now keeps the outgoing live scene on screen until the adjacent
  page's exact manifests and model bytes are fully fetched, its texture images
  are decoded, and the shared WASM module is initialized. The incoming canvas
  briefly retains its generated reference frame while Rust constructs the new
  scene; progress covers are presentation-hidden and only become visible for
  real errors. This extends the existing shared WebGPU-device and decoded-image
  caches without eagerly retaining the roughly 246 MiB complete museum.

- Made location selection mean a fresh arrival at the recovered first spawn
  (2026-08-20). Selecting another museum level now clears only that destination
  level's remembered inspection camera before navigating, then starts at its
  manifest-declared initial section and viewpoint. Ordinary Back/Forward use
  and build comparisons still retain their existing per-level camera state.

- Promoted every recovered G2D panel to the same first-class synthetic-exhibit
  contract as M3G weapon and effect nodes (2026-08-20). One catalog helper now
  supplies shelf cards and detail navigation, so Previous/Next walks all 11
  panels in source order, visible names and document titles follow the active
  panel, and sibling panels switch inside the resident page without rebuilding
  its viewer. The raw G2D pack remains a container rather than an extra exhibit.

- Made synthetic M3G nodes first-class museum navigation entries (2026-08-20).
  One shared catalog helper now owns the weapon/effect labels used by both the
  shelf and detail page, so node 22 is `AK-47` rather than inheriting the
  container name `pers.m3g`. The parent and its weapon children form a
  bidirectional sequence (`pers.m3g`, AK-47, Groza, L85, then the next raw
  exhibit), while the build lens stays attached. Switching between sibling
  weapon nodes updates the resident plain-M3G viewer in place, including
  browser history, the footer links, document title, selected mesh, framing,
  and visible item name; returning to the composed parent remains a real viewer
  transition because it uses a different scene contract.

- Joined the standalone Mascot enemy weapons to those synthetic M3G weapon
  exhibits by recovered gameplay slot (2026-08-21). AK, Groza, and L85 each
  expose one `model + textures` comparison with the three distinct M3G
  material tiers followed by the 196-pixel and 256-pixel Mascot mesh/atlas
  tiers. The comparison works in both directions and preserves the exact M3G
  node in its URL. The redundant `weapon node` control is gone: the existing
  first-class Previous/Next sequence remains the sole weapon-type navigator
  and still swaps sibling M3G nodes inside one resident viewer.

- Stabilized the combined level BUILD selector order (2026-08-20). Catalog
  payload order can differ depending on which byte-distinct map page was
  opened, so it no longer determines presentation order. Every level now
  lists the M3G phone builds first and keeps all Sony Ericsson Mascot builds
  together at the bottom, while preserving recovered order within each
  runtime family. The resident viewer receives that exact same ordered list.

- Serialized museum WASM initialization across active and speculative pages
  (2026-08-20). The wasm-bindgen module wrapper owns one mutable instance and
  is not reentrant: letting adjacent-page warming call its default initializer
  while the visible exhibit was starting could replace the live resource table
  and leave otherwise-valid viewer handles out of bounds. Astro page swaps now
  retain one initialization promise per absolute module URL and every viewer or
  warmer shares it. Root-relative generated-asset normalization also keeps
  warmed placement inputs out of the current `/museum/<sha>/` directory. The
  split game boot now releases held aim input only after the full resident game
  exists; hiding a tab while the lightweight menu boot is active therefore
  keeps music alive without calling a resident-only method.

- Added Whistler's rescue-key hint without altering the recovered dialogue
  state machine (2026-08-20). His successful first-aid reply now retains the
  original line and continues it inline with a localized, colloquial
  explanation that he has a stash deeper in the Zone and this is its key. The copy lives in each
  language manifest, is cut into that language's active bitmap font, and is
  drawn only for Whistler's successful-rescue text slot. It adds no extra
  choice or dismissal press and grants no duplicate quest item; the persisted
  rescue flag remains the sole owner of the modern l9 stash unlock.

- Closed the mixed-language inventory chrome (2026-08-21). The recovered N70
  presentation spells Inventory, Info, Search, Trade, Character, and Parameters
  with Russian-only five-pixel sprite groups, while its visible item-stat,
  Weight, and Price text slots were left in English. Localized play now replaces
  the caption groups with equal-height active-font runs, and the manifest owns
  every inventory/exchange caption plus the shortened Use action. Reviewed
  Russian overrides and the translated catalogs also correct the exposed Latin
  placeholders without modifying the immutable source archive. The selector
  order is English, Russian, Ukrainian, Belarusian, Polish, Czech.

- Made museum Previous/Next navigation resident at the browser-session layer
  (2026-08-20). Detail pages now swap through Astro without replacing the
  window, stop the departing scene loop, retain one WebGPU adapter/device and
  decoded-image cache, and warm both adjacent pages plus the exact placement,
  model, and texture inputs they reference. The 616 raw catalog resources are
  only about 3 MB, but generated scenes and snapshots occupy about 246 MB, so
  instantiating every exhibit eagerly would be wasteful; bounded adjacent
  preloading removes the visible restart while avoiding that derived-data
  residency. WebGL2 remains correctly per-canvas because its device owns the
  canvas GL context. A browser regression crosses two real Mascot exhibits and
  proves the window and opaque WebGPU-device identity both survive Next.

- Repaired the shipped l9 section-8 stash dead end with one explicit modern
  campaign rule (2026-08-20). Both the M3G and Mascot level payloads gate the
  sole section 4 -> section 8 route on temporary quest item 127, but neither
  lineage has an l9 source for it and location loading deliberately clears all
  quest-item slots. Giving Whistler a first-aid kit already sets the persistent
  `gave-first-aid-to-whistler` save flag, so that flag now satisfies only this
  otherwise-impossible connection. Item 127 remains location-local and every
  other keyed edge stays recovered. Whistler's choices and Rusty's same-press
  free-radio bug are unchanged. Gameplay input and HUD presentation now call
  the same engine-owned connection query, so this repaired edge shows the
  usable reticle instead of retaining the locked-door icon.

- Audited the surviving builds for the reported flashlight, SEVA, enemy-audio,
  town, and carry-limit behavior (2026-08-19). High-detail builds preserve a
  dedicated flashlight inventory sprite for item 104 plus its 0.4 weight and
  50 price rows; lower-detail sheets omit the sprite. No recovered build gives
  it an activation branch, equipment slot, input, state flag, dialogue, or
  scripted award, so it is named but remains inert. `Lamp1_00` through
  `Lamp3_00`, `LampGlare1_00`, and the `Lights.m3g` palette are separate placed
  environmental scenery, while item 123 is the unrelated Flash artifact.
  Items 105-106 remain unresolved: 105 has no sprite and 106 has device-like
  art but is rejected by the original inventory insertion path. SEVA is the real
  item 113 in every recovered item table and an authored pickup in l15 section
  3 in both 3D lineages. As the one accepted availability aid, completing
  Parent's coffee-maker battery quest changes l1s0's novice merchant into a
  military-skinned `Secret` tier, carrying only unlimited green military
  medkits, SEVA, and SSP-99. The distinct ending-only `Letov` tier remains the
  free seven-artifact merchant. The secret rule derives from Parent's existing
  save-backed dialogue phase and the Letov rule from the resident ending scene;
  neither adds a campaign flag or dialogue action, and every recovered merchant
  list otherwise stays exact. A
  non-radiation hostile hit reaches the live
  `applyDamage` path and reuses rifle-fire track 1; 12 M3G builds retain that
  cue and the eight documented silent-tier builds omit it. No town name,
  location constant, map slot, dialogue, or resource was found in the named
  N70 source or any recovered lineage; all location IDs 0 through 16 are
  accounted for, with l9 merely the unnamed pass. Finally, the recovered game
  restores the carried-weight value after a failed overweight pickup, but its
  transfer screen still removes the rejected item and can clear its
  corpse/stash trigger. The exact Java/Rust oracle preserves that retail
  defect. Shipped play now treats the transfer as a real container instead:
  refused items remain on its counterparty side and player-side gifts move
  into it rather than being destroyed.

- Removed the remaining visible M3G grass-tile joints (2026-08-19). Exact
  cardinal placement had closed the geometry crack, but `GrassPlot1_00.z1`
  and `GrassPlot2_00.z1` independently quantize their intended half-repeat
  texture scale to `0.5005284` and `0.4982`, leaving a visible texel-grid
  discontinuity. Placed upward-facing `texgr2.png` surfaces now derive the
  nominal half-repeat grid from their world position; standalone Z1 scenes,
  vertical edging, other materials and Mascot remain byte-faithful. The l2
  grazing browser canary and a structural world-UV assertion cover both parts
  of the join.

- Kept separately placed M3G terrain tiles watertight (2026-08-19). Recovered
  quarter-turn level placements passed through quaternions and reached the GPU
  with roughly `1e-7` basis residue, so authored shared endpoints could differ
  by a millionth of a level unit and expose the clear colour between separate
  draws. The shared scene path now canonicalizes only complete, static cardinal
  M3G bases before both static assembly and live animation evaluation. Mascot,
  arbitrary and animated transforms, general matrices, and standalone models
  retain their recovered transform path. A non-vacuous endpoint regression and
  a fixed browser view cover connected grass and clearing geometry.

- Deduplicated encoding-only PNG variants on the all-build museum shelf
  (2026-08-19). The exporter now records a decoded RGBA identity in addition
  to each immutable source SHA-256. Same-named, pixel-identical PNGs share one
  card while its build targets still resolve to their distinct source bytes;
  `sfire1.png`'s 1,618-byte and 1,645-byte encodings are the regression case.

- Named the active museum build lens in the exhibit footer (2026-08-19).
  The persistent Previous/Next strip now says `all builds` for the corpus or
  shows the exact archive selected by a build filter; its links and label are
  derived together whenever history applies a new lens. The museum also keeps
  that lens in session storage: returning through the home-page Museum link
  restores the last device build for this tab, while an explicit URL filter
  still wins.

- Corrected level framing after a resident renderer switch (2026-08-19).
  The combined museum scene holds every M3G and Mascot build, whose recovered
  coordinate bases cannot share one aggregate bound. The Frame action now
  uses the selected build's whole-level bound, matching the build-specific far
  plane and movement scale already in use. A browser regression frames both
  lineages in one live viewer and checks the recovered axis/scale conversion.

- Gave composed standalone M3G character turntables a neutral charcoal contrast
  field (2026-08-19, narrowed 2026-08-20). The recovered `pers.m3g` faction
  atlases contain nearly black coat and backpack texels; against the former
  black clear those correctly rendered rear surfaces appeared absent. The
  presentation-only field now applies only while the viewer composes a
  character. Raw synthetic weapon nodes retain the ordinary near-black museum
  field, while level backgrounds and all source textures, materials, winding,
  culling, and lighting remain unchanged. WebGPU readbacks pin the composed
  front/rear silhouette and the raw-node field separately.

- Simplified public museum navigation to one mode per exhibit (2026-08-19).
  Standalone 3D artifacts are orbit-only; assembled levels are fly-only and
  always draw the whole resident level. The redundant fly/orbit and
  whole-level controls are absent where they have no alternative. Rust owns
  the same policy: direct mode/scope calls cannot restore removed states,
  stale serialized camera modes are normalized, old `?scope=section` links
  are cleaned, and framing a level retains fly mode while releasing pointer
  lock for the next click. Gameplay and renderer-level section probes remain
  outside this public-museum policy.

- Replaced the packaged M3G game's character artwork with the higher-detail
  Sony Ericsson K750 Mascot bodies and matching weapons (2026-08-19). The play
  exporter carries only the four body meshes, three weapon meshes, two action
  tables, and two indexed atlases needed for that one-off port. Shared Rust
  converts their Z-up fixed-point geometry into the existing M3G character
  coordinate and timing contract, so level placement, combat, animation codes,
  and gameplay state do not change; incomplete/custom content trees retain the
  original `pers.m3g` fallback. Level manifests keep their recovered raw object
  byte for provenance, while production branching now goes through the typed
  `LevelObjectType` vocabulary instead of unexplained integer comparisons.

- Closed two museum fallback/rendering gaps (2026-08-19). Browser-ready PNG
  resources that deliberately have no redundant derivative now open their
  published source blob directly, and site export fails if any published
  exhibit has no rendering branch instead of emitting a "format research in
  progress" dead end. The CPU prerenderer now also honors a sprite's explicit
  `camera_aligned` flag. This keeps the two fixed, orthogonal planes of the
  Fire1, LampGlare1, and RedGlare exhibits crossed instead of flattening both
  into camera-facing cards; the live GPU and generated previews now apply the
  same SceneV1 policy. Their cards are static upright PNGs rather than animated
  top-down turntables, and original PNG resource pages remain simple still
  images. Image cards with no redundant derivative use the published source
  blob, including both `textree2.png` variants.

- Staged the browser game's startup around its real Rust chrome (2026-08-19).
  WASM and the manifest load concurrently; only the complete `ChromePack`
  inputs (packed UI, standalone HUD images, languages, and reading tables) are
  prioritized before `PlayBoot` presents an interactive 176x208 menu. All 17
  levels plus models, textures, sprites, and the long ending track then fetch
  in the background.
  The full `ModernGame` adopts the exact menu cursor, open child window,
  locale, settings, save slot, hidden-code/audio state, and any narrative
  engine commands, so the handoff neither resets navigation nor loses a skip
  entered during a slow level request. The exporter now converts every browser
  sound to Ogg Opus at build time: both menu MIDIs, all five AMR effects, the
  hidden excerpt, and the seven-minute ending track. A game session randomly
  chooses the N70 or Sony Ericsson/Samsung menu composition, while WebAudio
  decodes the whole browser audio set through one asynchronous path. Original
  MIDI, AMR, and WAV parsing no longer exists in the WASM playback endpoint.
  The menu renders use constrained 48-kbit Opus; the full-band hidden
  guitar recording uses constrained 20 kbit/s after the original 10-kbit
  derivative audibly damaged its attacks and high end. The source MIDI stays
  authoritative in the preserved archives but no longer duplicates its
  browser-ready render in the deployable play tree. The short tracks are boot
  members; the long ending Ogg joins the same decoder after background content
  arrives, so it cannot delay the first interactive menu.
  This removes the former 1,307,251-sample MIDI synthesis and 727,650-sample
  excerpt decode from the UI thread. The sound-confirm gesture applies its
  start immediately; the removed two-frame queue is no longer a second owner
  that can strand an already decoded track. A live-source browser assertion
  guards the complete director-to-WebAudio handoff.
  A browser regression holds `l0` unavailable, navigates the Rust menu into
  Settings, then proves that same screen survives the completed handoff.

- Reused one shared Settings widget from both the startup and in-game pause
  menus (2026-08-19). The pause list now includes Settings and returns to its
  exact retained list cursor. A localized Fullscreen row sits between Sound
  and Language, displays the host's current on/off state, and emits one typed
  host action; browser fullscreen/escape changes and native borderless-window
  changes synchronize back into that same row. Browser play appends localized
  Upload Save and Download Save action rows directly after the value rows;
  they carry no value column, Download is disabled without a slot, and both
  are available from either menu path. All six possible rows fit the viewport
  without a settings scrollbar. The redundant page-level fullscreen and
  save-transfer buttons are gone. Vibra remains intentionally hidden while
  its persisted bit and runtime behavior stay intact.

- Kept inventory items and selectors on one panel-grid geometry (2026-08-21).
  Both equipment and exchange strips reserve complete eight-pixel cells and
  center item art inside them. Because MIDP `drawRect` includes both endpoints,
  the selector subtracts one from the selected item's grid span: 23 pixels of
  draw extent cover the pistol's complete 24-pixel width and 15 cover the
  jacket's 16. The player's authored two-pixel top inset applies to item sprites
  only: its cursor uses the full row and closes on the same final visible grid
  line as the merchant cursor. Native and browser canaries compare those
  differently sized footprints and also walk plain inventory to its tail,
  verifying the selector footprint and an unchanged grid phase.

- Matched Mascot character weapons to the equivalent M3G composition
  (2026-08-19). Ordinary enemy variant 0 now carries the AK74 companion because
  the M3G factory attaches node 22 to that variant. Special characters instead
  follow their registry accessory field exactly: 0 remains unarmed, while IDs
  22, 23, and 24 attach AK74, Groza, and L85 respectively. This removes the old
  hard-coded registry-index guess without arming characters gameplay leaves
  unarmed, including the special characters exposed by l0 and l12.

- Made whole-level flight readable and consistent (2026-08-19). Every level
  now uses one fixed 90-source-unit-per-second keyboard speed (360 with Shift),
  calibrated between the previous N70 `l0` and `l5` entry speeds; Mascot maps
  apply their recovered `0.0245` world-to-model factor after that shared speed
  so Sony Ericsson flight is not about forty times too fast. Mouse flight keeps
  its slower ratio, while the shared camera retains size scaling for
  non-museum standalone hosts (public standalone museum exhibits are now
  orbit-only).
  While a whole-level inspection camera is outside every recovered room, each
  room is rendered under a neutral inspection-only ambient so zero-ambient
  maps such as `l5` remain visible between boxes. Entering any room immediately
  restores its exact recovered light slice, and section scope/gameplay never
  receives the fallback. Prerendered built-map cards use the same outside-only
  ambient through the level-aware CPU renderer.

- Corrected the mirrored Mascot level basis (2026-08-19). The K300 loader's
  scenery, oriented-prop, and interactive placement calls pass
  `(x, -z, y) * ag.var_float_a`; the shared conversion had implemented
  `(x, z, y)` despite documenting the negative Z. Sony Ericsson placements,
  enemies, viewpoint positions, viewpoint yaw, default room framing, and
  built-map cards now occupy the recovered basis and face the same physical
  side as their Nokia/M3G counterparts. Standalone MBAC presentation remains
  unchanged.

- Expanded the museum's weapon and glow exhibits (2026-08-19). Every `g2d`
  container is split into separately addressable museum nodes rather than one
  undifferentiated resource card. The N70 pack therefore exposes its seven
  recovered packed images plus four production-rendered weapon sequences as
  11 cards and selector options. Each page names its four packed first-person
  weapons and shows each one through a
  Rust-rendered repeating fire/reload sequence using the production
  `Hud.drawWeaponAndMuzzleFlash` coordinates, selected build `d` metrics, and
  `wm.png` flash. Museum frames are held 20% longer for inspection without
  changing gameplay timing; the switch transition is intentionally omitted.
  The original `pers.m3g` card keeps its filename, while a separate `m3g nodes`
  shelf exposes weapon nodes 22–24 as weapon-only pages with no character
  mesh or animation. Those pages and the corresponding standalone Mascot
  weapons share a gameplay-slot-based model comparison instead of presenting
  their source filenames as unrelated objects. Each node derives bounds from
  the exact frozen frame-zero
  pose and has a revisioned camera-state identity, so orbiting pivots on the
  selected weapon instead of its bind pose, animation sweep, or the full
  character rig. Standalone MBAC weapons and these node exhibits open in a
  geometry-derived side-on/profile (broadside) view: the camera direction is
  perpendicular to the principal barrel axis, while normal orbit remains
  unrestricted. The standalone character and weapon presentation also ignores
  `pers.m3g` light node 50 as illumination: the recovered game duplicates that
  node with rendering disabled and reads only its animated transform as a
  muzzle-flash locator. The presentation replaces it with a neutral 1.5×
  ambient fill, chosen against the shared weapon material's 149/255 ambient
  reflectance, while keeping node 50 documented in the archival node
  inventory. The same shelf
  makes the M3G-lineage `Fire1`,
  `LampGlare1`, and `RedGlare` effects directly discoverable.
  Standalone MBAC weapon exhibits use a dedicated frozen inspection SceneV1
  and remain static. Sony Ericsson levels separately load the animated SceneV1,
  preserving each weapon's one-bone MTRA hand-attachment channel alongside the
  character pose instead of sharing the standalone freeze. The M3G `sfire1.png`,
  `sglare1.png`, and `sredglare1.png` pages now
  lead with a normalized crossed-sprite view: two fixed planes intersect at
  90 degrees and retain the recovered additive mode. Fire1 cycles its recovered
  five leading crops at 200 ms each; both glare effects remain static. Their
  native card preview is one upright, offset
  three-quarter PNG that shows the orthogonal return without a top-down axis
  or animation; the original source PNG has its own plain-image catalog card
  instead of being repeated inside the effect exhibit. Fire and
  lamp glare use their recovered registry semantics. Red glare has no surviving
  placement, so its static additive crossed-sprite view is explicitly a comparative
  reconstruction from the recovered sibling glare rather than a usage claim.
  Standalone model texture sets and all character skin / weapon
  combinations are decoded and GPU-uploaded before the loading cover is
  removed, so their selectors swap resident bind groups in place without page
  navigation, fetching, decoding, or upload. Native M3G exhibits continue to
  feed their original M3G blobs to the browser parser; SceneV1 derivatives are
  reserved for Mascot and reconstructed sprite presentations.
  Special interactive characters preserve the separate Sony Ericsson switch
  table rather than translating M3G accessory IDs into MBAC weapon names:
  object 52 in L6 is armed with node 22 by M3G but explicitly loads no weapon
  companion in the recovered Mascot code, eliminating the spurious AK that
  previously crossed the Sony Ericsson stalker's hands.

- Simplified the public museum and Play chrome (2026-08-19). Play now reserves
  its status output for failures instead of announcing ordinary loading,
  arrival, save/load, fullscreen, and gameplay transitions. The museum no
  longer carries its index instructional lead or visible per-resource render
  status badges, and the site-wide preservation disclaimer appears only on the
  dark-themed home page.

- Made the public museum build lens device-based (2026-08-19). The 46
  provenance-preserving source archives remain distinct in the research
  catalog, while the museum combines their localization siblings into 25
  canonical device archives and collapses byte-identical occurrences. A
  kind/name family is one index card with byte-distinct payloads reachable as
  variants. Canonical archive identities now propagate through model texture,
  character skin, sprite-atlas, placement, and node-usage sets, so choosing a
  lower-spec Nokia or similar device selects that build's lower-resolution
  textures instead of silently retaining the N70 atlas. Index deduplication is
  strictly content-hash based: byte-distinct same-name localization payloads
  remain separate cards (including both Czech and Russian N70 `d` packs).
  Built maps are the deliberate semantic exception: the index now has one
  ordered card for each of `l0` through `l16`, and its one build selector
  includes both M3G Nokia/Samsung and Mascot Sony Ericsson payloads. Every
  placement manifest, model, texture, sprite, parsed scene,
  and GPU range for both lineages is resident before the loading cover is
  removed. The build selector therefore performs no navigation, request,
  decode, or upload: it selects a resident build range and converts the same
  physical camera between the recovered `(x, y, z)` M3G and
  `(x, -z, y) * 0.0245` Mascot bases. Animation time is synchronized across
  every resident build, so pause and scrub select the same recovered instant
  before and after any build/runtime switch. Resident model identity includes
  the complete per-material texture hash array as well as model and override:
  identical M3G geometry in a low-end Nokia build can no longer alias the
  first high-resolution N70 atlas loaded for that geometry.

- Separated standalone Mascot presentation from recovered level placement
  (2026-08-19). Standalone MBAC exhibits retain their reviewed Z-up inspection
  orientation, but Mascot level assembly no longer composes that museum-only
  180-degree presentation turn into every placed object. The separate Z1
  museum presentation now converts its recovered M3G `(x, y, z)` basis to the
  equivalent MBAC `(x, -z, y)` Z-up basis and uses the same useful-facing
  presentation turn; Z1 inside an M3G level remains faithfully Y-up. Z1 has no
  character-weapon nodes or weapon semantics, and no weapon filtering is
  applied to it.

- Restored the scripted third-person player's equipped long gun and faithful
  face culling (2026-08-21). `configureThirdPersonPlayerEquipment` in the
  reviewed Java and strict transliteration maps weapon slots 1/2/3 to
  `pers.m3g` user IDs 22/23/24 while pistol slot 0 adds no mesh. Shared level
  composition now keeps all three Sony-ported/M3G weapon components resident
  and tags them by weapon slot; the live presenter reveals only the current
  slot alongside the animated player body. Live native and WASM play also use
  recovered back-face culling: `configureThirdPersonPlayerMaterials` creates
  no `PolygonMode`, so JSR-184 retains its default `CULL_BACK`. Museum
  inspection remains deliberately two-sided, and material-level `CULL_NONE`
  exceptions remain honored in play.

- Finished the hidden Letov first-camp replacement as the distinct
  `autumn_camp` scene (`l1s4`, replacing ordinary `l1s0`) (2026-08-19).
  Activating `letov` makes native and browser hosts assemble the same shared
  variant on arrival: Sky2 and its common recovered environment profile
  (ambient `0xad9cad` at `2.0`, background `0x392e3d`) replace Sky1; all five
  camp characters form a tighter ring around the recovered fire while leaving
  its camera sightline clear, use Makhno's seated pose, and carry no weapon
  components. A sixth,
  non-interactive seated body shares the player camera's horizontal position,
  sits directly below it, and is turned 180 degrees to face the fire; its
  seated legs represent the main character in the 176x208 view. Play reports this
  scene as `l1s4`. The
  first-person weapon and weapon readout are absent, the pistol is removed from
  carried inventory, and the engine blocks both the fallback shooting arm and
  map access while retaining Fire for dialogue, connections, and the merchant.
  Pause-menu saving is greyed out and inert while the autumn camp is resident.
  That merchant offers every artifact type as unlimited free stock, and
  artifact activation now refuses a fifth equipped item without applying a
  hidden stat effect. The long
  one-shot `death_music` channel starts only
  while this exact scene is resident, ends at its decoded sample boundary,
  and routes through the ordinary timed death/game-over flow. The one-shot
  hidden-code request is consumed once an active campaign enters the resident
  camp, not when a previous l1 session merely preloads it behind Main Menu, so
  leaving through Main Menu, death, or any later session exit cannot stage it
  again; only typing `letov` requests another autumn camp, never a menu-music
  loop count. Scene identity,
  sound, shop policy, combat policy, and renderer-derived interaction bounds
  are not persisted as duplicate campaign flags. The four camp aliases and
  supplied monologues remain presentation-only: Рябинов owns the eight
  `Мы будем…` lines, Селиванов the eight `Flying home…` lines, and Летов owns
  the three supplied `Словно…` lines.

- Main-menu save loading now clears the persisted pause flag before entering
  `Playing`, matching the existing pause-menu Load Game route (2026-08-19).
  A save created from the pause menu therefore restores with live directional
  and menu input instead of leaving an input-inert paused session behind the
  gameplay screen.

- Made exchange browsing one counterparty-to-player sequence and reformatted
  item information (2026-08-18). Trade and transfer screens now open on the
  top counterparty strip; wheel/W/S input walks every counterparty item before
  crossing into the player's inventory, and reverse input crosses the same
  boundary backwards. The recovered direct panel toggle remains classified
  for the strict path. Exchange chrome derives both viewport offsets from the
  engine cursors on every frame and stores no shadow selection. Item text now
  keeps localized authored row boundaries visibly separated and renders
  numeric runs—including decimal points or commas—with the yellow highlight
  face; the selected weight, carried weight, and price readouts use the same
  number renderer, leaving their labels and units in the regular face.

- Distinguished unavailable dialogue choices without duplicating campaign
  state (2026-08-18). The engine still resolves each logical row through the
  recovered condition branches, including the original self-loop when an item
  or money requirement is unmet, but now exposes whether that resolved target
  can leave the current node. The shared dialogue renderer dims unavailable
  rows and the shared selection owner skips them on entry, up/down navigation,
  and confirmation; a node with no actionable row emits no choice. It does not
  re-evaluate inventory, money, or quest flags in presentation code. The
  original N70 rendered and selected these no-op rows like ordinary choices,
  so dimming and skipping them are intentional usability improvements over
  verified recovered behavior.

- Made clipped list windows keep their selected row visible (2026-08-18).
  The shared `ListChrome` viewport derives one scroll offset from the selected
  row's real layout, including wrapped journal-row height, and applies it to
  both text and the animated cursor. The pause menu therefore scrolls its
  final Journal row fully into view instead of moving an off-screen cursor;
  the journal list uses the same rule rather than a separate fix.

- Stabilized radio dialogue auto-scrolling across browser refresh rates
  (2026-08-18, cadence corrected 2026-08-19). The recovered radio-only path
  waits 50 actual paints and then advances by `fontHeight >> 3` on every paint;
  unlike the title crawl, the bytecode defines no wall-clock interval, so its
  speed depends on the phone's achieved frame rate. Modern hosts normalize it
  to a conservative 10-paint/s N70 presentation cadence: a five-second hold
  and the original per-paint pixel step. A 60--144 Hz display therefore no
  longer shortens the pause or races through the transmission.

- Restored the enemy blood target marker in native and browser play
  (2026-08-18). A successful shot now records the original held
  `enemyTargetMarkerSprite` state, selects the low or high authored
  `pers.m3g` anchor from the enemy stance, and keeps `blood.png` visible for
  the recovered 200 ms recoil window. Every M3G room carries one hidden
  resident marker; the shared presenter moves and enables only the active
  room's billboard, so native and WASM cannot disagree or leave a marker at
  another room's origin.

- Restored the visible actor in third-person room transitions (2026-08-18).
  Locations 2, 3, 10, and 15 now assemble the recovered `pers.m3g` player
  body and attachment into each resident room, hidden until the engine's
  existing third-person transition latch activates it. `GameFrame` carries
  the recovered two-leg ground path, `base yaw + 180 + path yaw`, and the
  masked 2400..2790 ms walking pose; one shared presenter applies the same
  translation, orientation, animation phase, and visibility to native and
  WASM primitives while the camera remains at its held first-person pose.

- Renamed the English saved-game row from "Loading" to "Load save"
  (2026-08-18). The correction is recorded against legacy text slot 22 in the
  English language manifest and folded into its ordinary `d` pack by the play
  exporter. The shared runtime still renders the same slot for every locale;
  there is no English-only presentation branch, and the manifest preserves
  exactly which recovered text was changed.

- Made browser mouse buttons unambiguous (2026-08-18). Once the first left
  click acquires pointer lock, later left clicks queue only the gameplay fire
  command; they no longer act as generic menu confirmation. Right click
  suppresses the browser context menu and routes through the same shared
  right-soft-key action as E, opening or operating the world map. Middle
  click uses the left-soft-key action shared with Q/Escape and opens the
  pause menu. Wheel rotation routes through shared Up/Down chrome input, so
  it changes dialogue choices and navigates captured menus without turning
  gameplay aim. None of the mouse bindings duplicates those actions in host
  code.

- Made held WASD/arrow aim continuous in modern play (2026-08-18). The engine
  now integrates a calibrated 40-degree-per-second initial rate and the
  recovered-derived 80/100-degree accelerated rates on each host frame while
  retaining the 200 ms acceleration threshold. This updates
  the authoritative gameplay aim itself, so the camera, interaction windows,
  and firing cannot diverge through a presentation-only smoothing state. The
  reversible policy is enabled for native and WASM play; the strict oracle
  configuration retains the recovered discrete 10 Hz stepping.

- Made searchable-body targeting follow the posed model (2026-08-18). The
  recovered generic interactive target remains the fallback for ordinary
  pickups and non-rendering consumers, but every live type-4 character
  primitive now retains the one interactive-record index that owns it. The
  live native and WASM hosts project that record's actual fixed-pose world
  bounds into aim space with a 10% edge margin, so the opening `/l0` corpse's
  search region follows its sideways body instead of an upright box around
  the placement point. The derived bounds are not persisted campaign state,
  and a level reload replaces them together with the resident scene. Native
  and WASM hosts retain that resident metadata across New Game and same-level
  save restoration; otherwise replacing the engine session silently restored
  the old vertical placement box after the browser had assembled the model.

- Made the play route boot immediately and added fullscreen (2026-08-18).
  Visiting `/play/` now loads bundled content and opens the game without a
  second Play click. Fullscreen expands that same loading or running canvas
  from the shared Settings row's browser gesture; the
  faithful canvas scales to the largest undistorted 176:208 rectangle. The
  redundant architecture and keyboard paragraphs were removed because
  controls already live in the localized in-game Help screen.

- Connected the recovered "Play more games" row to the modern STALKER site
  (2026-08-18). Shared chrome now emits one URL host action targeting
  `https://www.stalker2.com/`; the browser opens it in a new, isolated tab and
  the native frontend delegates it to the platform's default browser. The URL
  has one owner in Rust, while browser and native code only implement the
  generic host boundary.

- Hid the Vibra option while retaining the vibration implementation
  (2026-08-18). Settings exposes Sound, Fullscreen, and Language; the shared row
  table drives both rendering and navigation, so there is no invisible cursor
  stop where Vibra used to be. The recovered vibration bit, persisted record
  shape, damage trigger, audio-director gate, browser `navigator.vibrate`
  endpoint, native haptics endpoint, and their tests remain intact for a
  possible touch-control pass.

- Made recovered target snapping an optional Aim Assist setting (2026-08-19).
  Modern browser and native profiles default it off so mouse deltas remain
  responsive after a target enters the crosshair; enabling it restores the
  recovered 300 ms steering lock. Target acquisition, firing, and crosshair
  feedback remain active in both modes. The shared Settings screen owns the
  localized row, and both hosts persist the third settings bit while continuing
  to accept legacy two-bit profiles.

- Replaced the phone-era Help paragraph with localized PC control rows
  (2026-08-18). Help now lists the shared WASD/arrows, Space/Enter, Q/E, R, H,
  B, and P bindings instead of Soft key 1/2 and numeric-phone instructions.
  Each row owns its key run separately from its translated description: keys
  draw through the yellow highlight face, prose through the regular face,
  wrapped continuations use a stable hanging indent, and a blank line separates
  bindings. Every language manifest carries the same semantic Help fields, and
  generated faces include those runtime-authored strings in their character
  set, so no locale needs a unique renderer or pre-wrapped paragraph.

- Centralized child-window return state and preserved every parent cursor
  (2026-08-18). `PlayChrome` now owns one window stack: opening Settings,
  Help, About, Journal, Inventory, or Character retains the exact parent
  window, and closing restores it. Child screens no longer carry bespoke menu
  cursor fields or reconstruct fresh parent windows, so main-menu returns do
  not jump to New Game and pause-menu returns do not jump to Resume.

- Unified and localized the Settings metadata, preserved the menu cursor on
  return, and refined Polish lowercase `ł` (2026-08-18). Every language now
  owns one `[settings]` record containing Sound, dormant Vibra metadata,
  Fullscreen, and Language labels; one row table drives the visible options, so Language no longer
  follows a hard-coded English-only path. Generated faces ship the
  reading table of the finished face rather than reusing their donor's page,
  which lets runtime-authored labels use the same added Cyrillic and accented
  glyphs as translated legacy text. Leaving Settings transfers the menu row
  that opened it into the reconstructed main menu instead of resetting to New
  Game. The lowercase Polish `ł` stroke still rises to the right, but its right
  endpoint is one pixel lower (row 4 instead of row 3).

- Kept exchange-screen cursors on the selected item after a transaction
  (2026-08-18). The recovered `ItemCarousel.activate` relatch remains
  available as policy and in the live gameplay oracle, where it resets both
  linked carousels to zero. The shipped policy now refreshes their counts
  without moving a still-valid selection and clamps only when a shrinking
  player or transfer list removes the selected tail, so repeated purchases
  no longer force a walk back through merchant stock. `ShopState` is the one
  cursor owner; chrome stores only viewport scroll and derives the selected
  item's pixel position from that cursor, preventing the icons and selection
  outline from drifting apart after a relatch.

- Fixed the Mascot colour key in generated previews, natural level ordering,
  and two character-exhibit defects (2026-08-16). The magenta in level
  previews was `t3.bmp` palette index 0, RGB (252, 2, 252) — the Mascot
  colour key, invisible to an earlier PNG-only sweep because it is a BMP.
  The materials were never at fault: the flag word's bit 0 already sets the
  alpha threshold, but BMP carries no alpha channel, so the recovered alpha
  test had nothing to reject. `level_snapshot_assets` decoded placement
  texture overrides, sprites and character skins with the general `image`
  decoder rather than the Mascot decoder that owns the index-0 rule, so
  every keyed texel came back opaque; the browser was unaffected because it
  reads the derived preview the exporter already builds through
  `mascot::parse_texture`. All three sites now route through
  `Texture::decode_catalog`. Ten previews were affected out of 334, and each
  one's changed-pixel count after the fix equals its former magenta count
  exactly. The regression test carries a canary asserting the generic decode
  still reproduces the magenta, so it cannot pass vacuously. Levels now sort
  naturally (l0, l1, l2 … l16) in the exporter, the frontend and the desktop
  `--list-levels`; an attempt to extend that to `resource_display_name` was
  caught and reverted by diffing generated catalogs, because it silently
  renamed twelve `i<slot>.png` payloads and would have regrouped their
  version families — that name is payload identity, not presentation. The
  character exhibit's selectors are independent again (the texture set is a
  page navigation, and the archetype and stance were read from the URL but
  never written back, so a navigation dropped them along with the build
  lens), and a death stance is exposed — not as a sixth stance, since its
  window is a function of the stance fallen from, so the exhibit keeps the
  movement stance while dying and restores it afterwards.

- Bound every level model's own texture, corrected free-look handedness, and
  made the museum open a whole level in 3D (2026-08-16). Level models were
  rendering white because `build_material_texture_names` in the site exporter
  had arms for `model/m3g` and `model/mascot-mbac` but none for `custom/z1`,
  so every `.z1` fell through to an empty list at catalog-ingest time; the
  placement manifests then carried no material textures, and `compose.rs`,
  which binds images positionally, pushed `None` per slot — which is a white
  pixel, silently. Only records carrying an explicit texture override (trees,
  sprites, characters) kept working, which is why a level read as "one tree
  textured, everything else white". Standalone z1 exhibits were always
  correct, because only the level-assembly route was affected. Measured over a
  full export: 6,720 z1 instances with no bound texture before, 7,840 with one
  after; the object-set merge key includes material textures, so 17 additional
  build-bound sets now correctly separate builds shipping different texture
  payloads. Free-look was inverted in fly mode, but not by a single flipped
  constant: orbit used `-=` and fly `+=`, and neither sign is universally
  right because the yaw basis has opposite handedness per up axis (`X × Z =
  −Y` for Y-up M3G, `X × Y = +Z` for Z-up Mascot), so matching fly to orbit
  would have fixed M3G and regressed every Mascot scene. The sign is now
  derived from the scene's up axis behind one shared entry point for all
  hosts, consulted only when a delta is applied so every default and restored
  pose stays bit-identical; the play page keeps its separately recovered aim.
  The 2D map view was removed, levels open in the whole-level render scope
  with `?scope=section` still available, and a level's card preview is now a
  real whole-level render built from the same manifest and assembler as the
  viewer, with sky meshes dropped to match the scope's default.

- Stopped alpha-blended geometry from writing depth (2026-08-16). Every
  pipeline set `depth_write_enabled: true`, so a fully transparent texel
  wrote colour with `srcAlpha = 0` — invisible — while still stamping
  depth, rejecting whatever was drawn behind it afterwards. The symptom was
  view-dependent (correct from one side, black from the other), which is
  the signature of unsorted blending, and it reproduced on both formats:
  M3G tree curtains erasing the row behind them, and `Fire1_00.mbac`'s
  additive faces erasing each other. `create_pipeline` now derives depth
  writing from `blend.is_none()` so a pipeline cannot hold a blend equation
  and a depth write at once, and `frame::TransparencyOrder` draws the
  opaque head in recovered file order followed by a blended tail sorted
  back-to-front by world centroid. `render_flag` was investigated and is
  NOT a depth bit in any of the three formats — it is M3G polygon culling,
  the Z1 material flag byte, and the Mascot material word respectively. The
  real JSR-184 control, `CompositingMode.depth_write_enabled`, is parsed
  but was dropped by SceneV1; every corpus value is `true`, the game never
  calls `setDepthWriteEnable`, and every shipped `Appearance.layer` is 0,
  so no recovered ordering or depth policy existed to honour. Both facts
  are now pinned by corpus tests so a future build carrying different
  values fails the gate instead of being silently overridden. Mascot has no
  reference implementation, so its rule is stated as inference: additive
  modes are treated as non-occluders because `dst + src` is
  order-independent, while alpha-tested cutouts keep their depth write
  since the shader discards them. Two regression tests on a real adapter
  were verified to fail against the pre-fix code, one covering two draws
  and one covering a single primitive occluding its own far faces, which
  sorting alone cannot fix. No golden changed, and not by luck: none of the
  23 museum visual goldens carries a blended material, and the only blended
  Z1 model in the 63-mesh corpus has no browser golden.

- Established that the wedge crossing the l0 road is recovered content, not
  a rendering defect (2026-08-16). It is `ForestDecors.m3g` primitive 3,
  M3G `user_id` 4: 48 vertices forming a two-band wall that follows the
  road's curve, textured from its own `texobj2.png` atlas cell containing
  dirt with a grass strip — a roadside embankment, buried at its lower
  band and grass-capped above. Being `CULL_BACK`, it disappears from
  outside the bowl and fills the frame from inside, which is why a museum
  free-flight camera sees it in a way the game's fixed viewpoints never
  did. The competing explanations were both disproved: the two ground
  meshes are adjacent halves rather than coplanar z-fighting surfaces.

- Simplified the site and museum around what the corpus actually is
  (2026-08-16). Archives are named `<device>_<language>` and build pages
  are addressed the same way (`/archive/builds/nokia-n70-ru/`), with the
  full digest kept on the page and a test that fails on any slug
  collision. Build rows now lead into the museum for that build, with the
  provenance page one click away; the lineage column is explained from
  `builds.toml` evidence and the table sorts by any column with scripting
  off. The separate `/archive/resources/` section was retired after its 16
  museum-orphans were rehomed first: ten `MANIFEST.MF` payloads onto their
  build pages, the three Mascot `.mtra` tracks onto the models they drive,
  the two `objects` registries onto the levels they bound, and the
  zero-byte payload into a per-build metadata table derived from the same
  predicate the museum routes use, so a future non-exhibit payload cannot
  silently become unreachable. The museum now lists each Mascot model once
  instead of twice, opening on the 256-atlas variant with a switcher
  labelled by texture resolution and owning builds. The atlas split is
  evidence, not inference: `t1/t2/t3.bmp` measure 196x196 in the seven
  non-K750 Sony Ericsson builds and 256x256 in the two K750 builds, and a
  payload-only predicate was rejected because it classifies only 133 of 164
  blobs correctly. A corpus test pins the comparison across all 82 names
  and records that "only the UVs differ" is false for every pair — all 82
  also differ in a retained 20-byte footer, and `Fire1_00` and `flash`
  differ in a polygon material word, which is exactly why `flash` is the
  one size-unequal pair. Single-bone Mascot models no longer animate
  (`weap_AK74`, `weap_groza`, `weap_l85`, `flash`), driven off the recovered
  bone count rather than filenames; their root was swinging by roughly 48
  bounding radii. The exhibit editor, the `stalker-exhibit` crate, and the
  cross-map exhibit scope were withdrawn — they had no users and shipped no
  documents, while the whole-level scope already provides the
  see-the-map-at-once view without authoring.

- Restored the recovered input/paint ordering in both hosts and gated the
  classes the playtest exposed (2026-08-16). Root cause of input being
  dropped before a screen's first paint is an asymmetry in the original:
  `ItemCarousel.context` is a static that `activate` shadows without
  assigning, `EquipmentScreen.render` is its only writer, and
  `EquipmentScreen.keyPressed` never sets it — while the transfer and
  trade screens' `keyPressed` re-establish it because their own `render`
  flips it mid-frame. That is safe on the device because
  `Application.showScreen` posts `canvas.repaint()` at activation and MIDP
  serializes `paint` and `keyPressed` through one event queue, so the
  activation paint always precedes the next key. Both hosts broke the
  ordering by routing DOM/winit input straight through while paints waited
  for the frame loop, so a carousel key landing first read boot context 0
  and was silently dropped — visible to any player on a slow machine or a
  throttled tab. `PlayChrome` now owns the repaint that `showScreen`
  posts and both hosts service it before routing input, the equivalent of
  `Canvas.serviceRepaints()`; the recovered drawing and the context
  assignment are untouched. Two further symptoms of the same ordering went
  with it: the browser only uploaded the overlay texture inside the
  animation frame (captures could composite a screen the flow had left),
  and the menu track's start cue — which `MainMenuScreen.activate` fires
  inside the key handler — was lost when the menu was entered and left
  between two frames. Both hosts carry deterministic negative controls
  proving the fix bites, and the browser test now asserts the composite
  with no settle at all (the previous 500 ms wait is deleted). New gates
  cover the four blind spots: every engine command consumed in a state has
  a live producer (this would have caught the loot freeze's five
  zero-producer commands), every chrome screen paints ink, no screen
  inherits the previous frame's pixels, the menu track holds its measured
  RMS rather than only a peak the renderer limits by construction, and all
  three hosts pick their swapchain format through one rule.

- Decoded the Russian text table and added Belarusian/Ukrainian draft
  locales (2026-08-16). The Russian text had never existed in decodable
  form: `_reference/localization/ru/text-glyphs.tsv` stores each slot as
  glyph indices into the bitmap atlas, only the 78-cell basic page was
  mapped, and `docs/VARIATION.md` still lists 365/395 Russian strings as
  placeholder-carrying. `tools/corpus/decode_localization.py` recovers the
  code page by reading the atlas cells: glyphs 78-117 are a Cyrillic-only
  page of exactly the 40 letters with no Latin-shaped cell to borrow,
  which is why the Russian and English builds ship a byte-identical font
  atlas. The decode is self-checking — slot 60 comes out as the Russian
  alphabet in order, slots 88 and 144 match lines already quoted in
  transliteration comments, and the English build never touches 78-117 —
  with zero unmapped glyphs across all 395 slots. `crates/stalker-content/
  locales/{ru,be,uk}.ftl` carry 387 messages each (395 slots minus the
  eight ledger blanks); `ru` is a release locale, `be`/`uk` are drafts
  machine-translated from it pending native review. Both drafts measure
  shorter than Russian at the recovered 115/150 px wrap widths, and a
  round-trip check caught a real decoder defect (glyph 5 read as Latin `s`
  instead of digit `5`, mangling numbers and dragging tokens into the
  Latin page). Glyph audit: both drafts are unrenderable with the
  recovered font today — `І`/`і` are missing only as codepoints (the atlas
  already draws the identical bare bars as Latin `I`/`i`; this font draws
  no tittle, so a code-page remap covers them without artwork), while
  `Ў ў Є є Ї ї ґ` need the Unicode-fallback path: cells are flat
  rectangles, so the breve on `Й` and the diaeresis on `Ё` cannot be
  composed onto other letters, and the Czech atlas (Latin-only, different
  page indexing, only acute/caron/ring) supplies nothing. Two findings for
  their owners: `docs/VARIATION.md`'s undecoded-Cyrillic claim is now
  stale for Russian, and `stalker-formats`' `BASIC_GLYPHS` labels glyph 77
  `&` where the atlas shape is unambiguously `%`.

- Ported the last recovered screens and fixed the first playtest report
  (2026-08-16). Inventory, Character, item-transfer, trade, and Help/About
  now draw draw-for-draw in shared chrome with byte-identical GPU-vs-CPU
  composites and real state-changing flows proven on archive pixels (equip
  outline, carried-weight change, an upgrade refused at level 1, a
  merchant purchase, a self-closing exhausted transfer list). Four defects
  from the first human playtest: **the loot freeze** was an invisible
  modal — every pickup opens the engine's transfer screen, `update`
  early-returns while a shop is open, and the five `InputCommand::Shop*`
  variants had zero producers anywhere outside the engine, so the campaign
  froze on its first interactive (l0 section 0's field first-aid kit);
  fixed by porting the screens and routing all five commands. **Stale menu
  repaint** was the recovered slide arms repainting only their 19 px label
  strip, relying on the device's retained canvas that our per-frame-cleared
  surface does not provide (measured 33,264 stale pixels). **Residual
  brightness** was the browser alone selecting an sRGB swapchain while both
  native hosts select non-sRGB, double-encoding already-display-encoded
  output: measured mean +48.1/255 per channel, worst +73; the rule now
  lives in one tested place, `stalker_gpu::display_surface_format`, shared
  by all three hosts. **Menu-music loudness** was measured rather than
  guessed: peak −2.9 dBFS with zero clipped samples after gain, so neither
  the mixer nor headroom; the harshness is the placeholder synth's
  non-band-limited voices aliasing against an 11 kHz Nyquist, and the
  recovered MMAPI level 80 was left as-is pending a device-curve decision.

- Passed campaign-level acceptance: a fresh profile completes the campaign
  frame-exact against the live transliteration (2026-08-14). Recovered
  topology: exactly one ending — Ghost's finale, the sole `trigger_ending`
  site across all 18 compiled dialogue graphs (machine-checked) — plus the
  timed DEATH failure mode; one true fork (spare/kill Manikovskiy at l10,
  the kill branch being the only route through the l11 exit point); every
  mission location wipes the map on load, making each mission's fights
  mandatory. Two full campaign oracle scenarios run in
  `transliteration/tools/stalker-gameplay-oracle/tests/n70_campaign_oracle.rs`:
  the maximal spare route (every optional job, all three merchant tiers,
  three retail save/continue sessions; ~44 s release) and the minimal kill
  route (radio-deal shortcut, l11, ending; ~35 s release), both boot to
  Ghost's ending with the full state+audio trace and aim comparison
  tightened to bit-exact (tolerance 0.0, was 2.5 degrees). Divergence
  diagnosis fixed four real engine defects: closed-form trig replaced by
  the recovered sine tables (including `acosDegrees(-1) = 0` via the
  index-144 early return), location loads no longer wipe the aim-snap
  timestamp, dialogue entry-node actions now fire on the dismissal press
  rather than at open, and the recovered digit-0 enter-current-connection
  arm was missing entirely (dead-end rooms were inescapable) — now bound
  on both hosts. Save/restore proven trace-equal at three distinct
  subsystem states, including an anti-radiation charge frozen through a
  journey and dropped at continue on both sides. The machine-checked
  coverage ledger (`campaign_coverage.toml`) accounts for all 17
  locations and the 18-dialogue branch union, with three reasoned
  uncovered dialogue arms; unreachable authored content is ledgered with
  evidence (l9's 127-gated section 8 and scripted code 50 on no interactive).
  The l5 item-129 requirement remains a dead edge, but a parallel item-127
  route reaches the same room and strands no content. Packaging landed for Linux
  (`just package-desktop` tarball, verified runnable) and the web play
  page (`just package-web-play`, safe-profile verified by
  `tools/package/verify_web_play_profile.py`); Windows remains untried
  (no cross toolchain in this environment).

- Closed the consolidation sweep (2026-08-14): every routed cross-lane note
  resolved. Audio emissions landed in the engine (footstep during sublevel
  walks at `legMillis % 800 < 100`, StopAudio on the load-routing and
  finalize arms, the recovered 0.8/0.5 volume table replacing the
  hardcoded 1.0) and are now oracle-verified frame-for-frame — the
  transliteration session exposes its deterministic MMAPI trace, and the
  gameplay oracle compares raw Stopped/Rewound/Volume/Started deltas every
  stepped frame; that comparison also exposed that the oracle's boot had
  been answering the first-boot ENABLE_SOUND confirm with "no", silently
  muting the reference. Section-transition camera legs now interpolate
  with the exact recovered arithmetic (500 ms yaw blend dropping pitch,
  two translation legs with leg 2's restarted clock, and `applyCameraBob`'s
  bitwise-AND `& 1000` phase — not modulo — pinned by the 1250 & 1000 =
  224 case). `thirdPersonTransitionActive` is real engine state from the
  recovered per-location table, ducking footsteps and hiding the HUD's
  weapon/reticle layer. Money notifications are an engine event with the
  recovered paint-frame lifetime including the byte-wrap under which a
  >127-FPS host never expires. OPENING_NARRATIVE is a true engine mode
  (WorldMode 14) with the simulation clock frozen, matching
  GameplayScreen's outer gate; the main menu is confirmed MIDlet-side. The
  recovered settings flow shipped (boot ENABLE_SOUND confirm, live
  toggles, the one place menu music dies). A previously routed note was
  REFUTED by bytecode: the N70 never hides consumed type-4 pickups — no
  hiding was added. "Play more games" resolved as a genuine no-op in the
  archive (no SiteURL in the manifest); modern policy now supplies the
  STALKER 2 site at the generic host boundary. The gameplay oracle now runs 16/16
  scenarios with per-frame audio comparison (merchant tiers 2-3, scripted
  arms incl. the give-panel discard, radio phase-1 broadcast,
  continue-to-different-location; arm 50 proven placement-less in every
  recovered level). Major find: a real transliteration defect — Java's
  `beginDialogue` switches to DIALOGUE synchronously before the update
  tail, but the transliteration deferred it, rolling an extra
  `resolveHostileAttack` on dialogue-opening frames under an open damage
  window; fixed with ledgers re-reviewed, 342 dialogue branches green.
  Deferred with named blockers: Inventory/Character pause screens (the
  3,139 lines of recovered InventoryController/ItemCarousel drawing),
  Help/About InformationScreen.

- Migrated the economy and interaction subsystems with frame-exact
  verification (2026-08-13): merchant trade (tiers 1-3 stock lists, the
  TradeScreen/ItemCarousel state machine with relatch-to-zero after every
  trade, sell +50%/buy -100% with only negative-balance rollback on an
  i16-wrapping balance), the complete pickup/transfer dispatch honoring the
  21-transfer/9-synchronous interactive split, equipment and upgrades (all
  seven artifact and six armor stat rows through one applyItemStatEffects
  with Java narrowing; dialogue give/take replays through the faithful
  inventory, closing the ledger's equipped-Battery deferral), the radio
  arm (right-soft order radio→map→weapon toggle; the location-10
  map-unlock-grants-radio branch), and the retail save/continue route
  (record subset onto boot statics, the world map over an unloaded world,
  confirm-reloads-level via a zero-length wall-clock journey). Five new
  oracle scenarios (13/13 total) extend the shared trace to defenses,
  accuracy, carry weights, equipped slots, upgrade counts, and a live
  exchange-screen comparison; the continue scenario runs two real sessions
  over one record store including destroyApp persistence. Preserved quirks
  include pay-and-lose overweight buys, unconditional sell credit,
  slot-0/pistol immortality, the rifle's implicit magazine weighing
  against the committed rifle weight, and the Battery removal's
  asymmetric +60 clamp. Fidelity fix: SPEAKER_RANGE_LAST 24→21 per the
  named Java. Honest gaps: merchant tiers 2/3 and most scripted arms are
  unit-tested but not individually oracle-driven; two documented
  liberalizations replace unreachable Java crashes.

- Recovered and implemented the audio subsystem (2026-08-13). The N70
  model from `AudioManager`: six tracks (menu MIDI "(c) 2003 Team H2O",
  rifle-fire/player-hit shared AMR, reload and weapon-switch midpoint
  latches, Fort-12 fire, footstep), one audible channel with stop+rewind on
  every play, everything one-shot, MMAPI volume 80 normal / 50 ducked
  (footstep during third-person transition; hit cue under the damage
  window), sound/vibration gates from RMS settings, stops on
  LOAD_LOCATION/FINALIZE/pause/hide, and exactly one vibration trigger
  (applyDamage, 100 ms). New shared `crates/stalker-audio`: track table,
  RFC 4867 AMR and SMF parsers (22 AMR + 140 MIDI corpus blobs parse),
  deterministic placeholder synth, and the single-channel `AudioDirector`
  with honest counters. Native plays all six tracks (AMR via the shell's
  proven decoder; in-process cpal/rodio blocked on the dev shell lacking
  ALSA pkg-config — recorded, not worked around); the browser plays menu
  music and defers the five AMR effects as counted-but-silent rather than
  fabricating the 3GPP ACELP quantization tables a Rust decoder would
  need. Engine-side emission gaps recorded for the engine lane, with exact
  sites: footstep during `advance_sublevel_connection` walk arms
  (`legMillis % 800 < 100`), StopAudio on the LoadRequested→LoadLocation
  arm and the connection-finalize branch, and `FrameEffects::sound`
  volume (hardcoded 1.0; recovered 0.8, 0.5 under the damage window).
  Deferred: AMR PCM decode strategy (vendor opencore-amr vs reviewed
  transliteration), GM timbre, settings UI wiring for the recovered
  sound/vibration gates.

- Recovered the faithful 176x208 presentation and shipped desktop play mode
  (2026-08-13). All 2D chrome now rasterizes in shared Rust
  (`stalker-present`: an LCDUI Graphics subset with all eight MIDP
  transforms, the full BitmapFont engine with exact wrapText and packed
  anchors, ChromePack decoding, and `hud.rs` as a draw-for-draw port of
  `Hud.render`) so browser and native pixels come from one code path. In:
  the weapon overlay with recovered reload/switch slides and per-slot
  muzzle-flash offsets, three reticle states, the interaction lock with its
  death-fall gate, soft keys with the recovered double left-arm call, the
  three-row health bar at its exact colors/anchors, radiation bar, mirrored
  500 ms damage overlays, world-map screen with the wall-clock travel
  marker, dialogue screen with the scrolling-title clock and overflow
  latch, main menu (first-selectable-index-1 preserved — "Continue"
  unreachable by navigation, as shipped), pause/journal menus, and
  `drawOpeningNarrative`'s bytecode-proven arithmetic. Opaque dialogue and
  menu screens are asserted BYTE-IDENTICAL between the composited GPU frame
  and the CPU chrome reference in both the native headless test and the
  browser test. `stalker-desktop --play` delivers the recovered
  menu→narrative→game flow natively (input-driven headless evidence: a real
  shot consuming ammo — fire faithfully refused during the recovered
  initial weapon-switch second — and the l1 Wonk dialogue with
  byte-identical chrome); the play page's DOM overlays are replaced by
  canvas chrome, and IndexedDB save persistence feeds the recovered menu.
  Documented approximations: money-notification lifetime in wall time with
  a delta heuristic (no engine event), per-frame instead of per-paint
  animation ticks, `thirdPersonTransitionActive` not exposed. Engine-side
  notes for the economy/interaction lane: consumed type-4 pickup hiding
  needs a per-interactive primitive map; transition camera legs need
  interpolated extraction; narrative/menu as true engine modes.

- Shipped the browser game frontend: the modern engine is playable at
  `/play/` (2026-08-13). `stalker-present::world_render_bundle` generalizes
  render extraction over the shared `LevelWorld` (a live `GameSession` and
  an `InspectionSession` produce byte-identical bundles, corpus-tested), and
  `Presentation::extract_game_frame` carries the dynamic state — player
  camera from the recovered viewpoint plus aim, per-enemy positions and the
  recovered per-stance pose clock (animation windows, end-frame hold,
  integer-exact approach interpolation, 500 ms death fall, frame-2000
  corpse hold). The play page imports a local JAR (museum convention),
  offers menu → new game/load, and plays the verified slice with its recovered
  chrome on a nearest-sampled 176x208 overlay while the shared 3D scene renders
  at the canvas's physical resolution: free aim on the recovered rail,
  the l0 bandit encounter with damage both ways and persistent corpses,
  first-aid/reload/pause, save as engine SaveGame bytes (in-memory slot
  plus download/upload), and the l1 camp conversation rendered with the
  original bitmap-font glyph runs at the recovered 150 px wrap, clickable
  and digit-selectable. Input stays behind `InputCommand` with the
  recovered key model (2°/frame stepping accelerating after the 200 ms
  hold) plus pointer-lock mouse aim. Browser evidence drives real combat
  (ammo 12→11→10, both bandits defeated, section cleared) and asserts
  ledger slot 144→146 across a dialogue choice. A probing find: camp
  speaker triggers live in l1's spawn section — l0's camp carries only
  item/money pickups. Deferred: desktop play mode (needs a stalker-gpu
  live-pose API and native text — presentation block), IndexedDB saves,
  recovered HUD chrome, audio hosts, transition camera animation,
  consumed-pickup hiding.

- Migrated the world-flow subsystems with frame-exact verification
  (2026-08-13): map travel (availability tables with the current-location
  override, arrival-time mission XP and phase writes, the input arms' exact
  wrap quirks, the 1000*pixelDistance/30 journey clock over the seventeen
  recovered `/d` marker positions, load-frame timing, and loadLocation's
  campaign half — mapAvailable and quest slots drop on every load while
  per-location cleared tables persist), quest-item-gated connections,
  radiation (oracle-exercised on l5's recovered radioactive marsh: tick
  cadence, truncating suit mitigation, anti-rad drain/refill, overlay
  release; the class-0 arm has no recovered instance and stays
  unit-test-only), progression (XP bands compared every frame; kobold phase
  flow end-to-end), and the complete ending state machine (FINALIZE trigger
  through timed phases to typed EndingTriggered/CampaignCompleted with no
  save on the finale path, asserted). The frame comparison surfaced three
  recovered statics the migration had missed — damage-window persistence
  across loads, visibility freeze during the cutscene, and hostile-attack
  gating in its second phase — now preserved. Quirks demonstrated: map
  rewards pay on every open (990 XP over three opens), l1's empty spawn
  section re-grants the map item from its clear-reward table. Gameplay
  oracle now runs 8 frame-differential scenarios; the dialogue oracle 342
  branch tests. Deferred: merchant/pickup screens and inventory UI, the
  radio broadcast flow, the retail save/continue route, ending
  presentation visuals.

- Added cross-map exhibit rendering (2026-08-13). `RenderScope::Exhibit`
  places multiple assembled levels in one scene using the exhibit board
  arrangement: board X/Y map onto the runtime profile's ground plane with a
  shared spacing scale derived from each level's anchor-to-board spread
  (identity for a single untouched level, unit-tested), and each level's
  root offset is applied to node transforms — never baked vertices — so
  animations, sprites, and live primitives keep recovered placements while
  per-owning-section lighting applies unchanged across flattened global
  section ranges. The editor previews multi-map documents in exhibit scope;
  fly speed is now locality-based (inverse-square blend of resident room
  spheres, continuous across room and map boundaries). Evidence: a real
  l4+l5 two-map exhibit rendering both maps' lit interiors in one top-down
  capture (disjoint board clusters, foreground asserted in both halves);
  Section/Level scopes and Firefox goldens byte-identical; WebGPU smoke
  5/5. Measured resident memory for the two-map exhibit: ~159 MB dominated
  by per-material texture copies — dedup by archive name is the recorded
  follow-up. Deferred: desktop exhibit loading, shipping public exhibit
  documents, 3D portal click-to-jump, `BoardRoom.visible` culling.

  **Superseded (2026-08-17).** The exhibit editor was removed, so that
  159 MB figure describes something no longer in the tree; the texture
  dedup it asked for landed against what is. Measured now, through the
  viewer's own resident-buffer report: `l0`'s seven-variant exhibit holds
  **every** build at once for 0.54 MiB, where the same seven unshared cost
  38.01 MiB — 1,519 material slots resolving to 17 uploads. Switching build
  is no longer a page navigation but an index written into
  `LevelPartitions::builds`, so no fetch, parse, upload or reload happens
  at all, and the camera and animation clock carry across.

- Implemented the modern-engine gameplay vertical slice with frame-exact
  differential verification (2026-08-13). `LevelWorld::build`
  (crates/stalker-engine/src/level.rs) is now the single executing level
  construction: `GameSession::load_level` builds and owns it for play and
  `InspectionSession::open_level` consumes the identical construction — a
  corpus test walks all 17 imported levels asserting both modes observe
  byte-identical results, and the museum/desktop hosts prove the inspection
  API unchanged (WebGPU smoke 4/4, Firefox goldens byte-identical). The
  test-only `transliteration/tools/stalker-gameplay-oracle` boots the
  transliteration's real headless session through menu → LoadingScreen →
  `/l0` on a virtual clock with retail RNG pinned and compares the live
  `GameSession` EVERY frame: mode, clock, raw 48-bit RNG state, health,
  ammo, money, XP, level, sections, enemy/damage state, item multisets.
  Five scenarios pass against the real archive: new-game player state,
  the l0 tier-0 bandit encounter (2-3 roll pattern, strict-> hit rolls,
  XP, clear rewards, save round-trip), damage-to-death (61%/3-damage
  rolls, timed DEATH mode, 3000 ms deadline), live inventory semantics
  (implicit-magazine quirk, money self-activation, unremovable pistol,
  five-slot quest cap), and a live camp NPC dialogue through the real
  aim-and-fire trigger chain with the synchronous DIALOGUE clock freeze.
  Deferred with reasons: exact sine-table aim geometry (closed-form
  equivalents under 2.5-degree tolerance; discrete outcomes exact),
  merchant/pickup screens, artifact/equipment stat effects, quest-gated
  connections, map travel, endings, and radiation oracle coverage
  (implemented engine-side, no radioactive section on the tested path).: the canonical tree now matches the N70 bytecode's
  numeric shape (2026-08-13). `just java-numeric-shape-check` reports 402
  methods across 35 classes with 0 ambiguous, 18 reviewed reordered, and 0
  different-arithmetic methods, and runs inside `just check` via
  `java-check`. The seven ambiguous entries were arity-only overload pairs,
  resolved by reviewed pairings in
  `java/reconstruction/mappings/m3g-n70/numeric-shape-resolutions.toml`; the
  validator now compares the named body and fails if a delegating adapter
  grows numeric opcodes (negative-tested). Hand-reviewing the 18 reordered
  methods surfaced one real defect the multiset acceptance had hidden:
  `World.animateSublevelConnection` computed `(base + aimYaw) + delta` where
  the bytecode computes `base + (aimYaw + delta)` — float addition is not
  associative, so camera yaw sat one ULP off during the first 500 ms of
  every sublevel transition, invisible to the oracles because both sides ran
  recovered code. Canonical Java and the transliteration now restore the
  original grouping with bit-exact guards on both sides (0x423c51ec vs
  0x423c51eb, verified to fail against the unfixed source). Remaining
  recorded leftover: per-basic-block ordering verification (advanceDialogue
  was reviewed at pattern level); detail and classification tables in
  `docs/PORT_PROGRESS.md`.

- Converted every recovered N70 dialogue into the DSL with per-branch live
  oracle verification (2026-08-13). All 18 conversations (44 phases) live as
  DSL data in `crates/stalker-content/dialogues/n70/`, installed
  automatically by JAR import; the machine-checked ledger accounts for the
  full dialogue text range 78..=308 plus 394 (217 slots referenced, 15
  skipped with reviewed reasons) and fails on drift against the compiled
  graphs, the transliterated tables, and the archive text table. The branch
  oracle (`transliteration/tools/stalker-dialogue-oracle`) walks every
  choice sequence of all 44 phases under reviewed seeds — 102 complete
  paths, 14 inert gated edges, 291 stepwise comparisons — through the live
  engine path (`import_jar` → `GameSession::advance` → `dialogue_view`),
  comparing rendered text slots and full campaign state against the strict
  transliteration, whose dialogue behavior is itself bytecode-gated by
  `port-oracle-check`. The oracle caught two real conversion errors (Rusty
  phase 3's same-press accept arm; Kainazovskiy unlocking
  `mapLocationOrder[12]`) and preserved recovered quirks as data (the
  double-`setWorldMode` re-open, Muzzle showing slot 186 on both answers,
  Rusty phase 5's dead Moonlight negotiation, `removeInventoryItem` never
  scanning slot 0). The typed vocabulary grew by evidence-backed money
  conditions and `adjust_attribute`/`unlock_location`/`close_location`/
  `travel_to_location`/`trigger_ending` actions. Deferred items (equipment
  Battery deactivation, entry-vs-dismissal timing for two empty-layout
  phases, travel/ending bookkeeping owned by future systems, semantic key
  renaming) are recorded in the ledger with reasons.

- Landed the modern native Linux desktop frontend and unified both hosts on
  shared execution (2026-08-13, merge 364c9da). `apps/stalker-desktop` is a
  thin winit/wgpu host: `cargo run -p stalker-desktop -- --jar
  _originals/nokia-n70_ru.jar` imports the JAR automatically, opens any
  recovered level (`--level`, `--list-levels`), and drives the same
  `InspectionSession` as the museum — orbit/fly cameras, `[`/`]` section
  switching over resident ranges, `V` viewpoint entry at recovered poses,
  `L` whole-level scope, `B` two-sided toggle, `--exit-after-seconds` for
  smoke runs. The museum's level assembly, camera controller, and
  scene-pass/lighting layer moved into shared crates
  (`stalker-scene::compose`, the `stalker-present` camera and render bundle,
  `stalker-gpu::frame` with `LevelSceneRenderer`), shrinking the WASM app
  from 2,876 to 1,808 lines; a drift guard forbids museum-local copies. The
  whole-level render scope, per-owning-section lighting, sky-visibility
  policy, and far-clip widening now live in those shared layers and are
  exercised by both hosts. Native headless tests render the real JAR
  offscreen and assert the browser pixel standard plus per-room lighting
  invariance; Firefox WebGL2 goldens stayed byte-identical through the
  extraction. Windows remains untested (the host is winit/wgpu-portable).

- Building the native host exposed two latent shared-path rendering defects
  that no gate had caught, because nothing pixel-verified an N70 M3G level
  in a browser (2026-08-13). First, the JSR-184 fixed-function lighting
  clamp was missing: l0 drives ambient 0x959595 at intensity 3 plus omni
  lights at 4 and 2, so `lit` overshot to roughly 1.75 and multiplied texels
  above their own value ("ultrabright"). `jsr184.wgsl` now clamps lighting
  to [0,1] before texture modulation, exactly matching the transliteration's
  `world_render.rs::pack_argb`; the change is injection-tested and provably
  a no-op for every checked Firefox golden, and every pre-existing pixel
  threshold passed unmodified after the clamp. Second, native surface
  selection double-encoded sRGB (browsers never offered sRGB canvas
  formats, so the museum was already correct); desktop surfaces and
  headless targets are now explicitly non-sRGB. Post-fix, the native l0
  player start matches the recovered game's own emulator frames — mid-tone
  tree canopies, olive terrain, tan road, correct camo bodies.

- Added the whole-level museum render scope (2026-08-13). The museum viewer
  can now draw every resident section of a level simultaneously in the
  original shared level coordinates — the `SM_level_editor`-style arrangement
  — with free flight continuing seamlessly across rooms.
  `Viewer::set_render_scope("section"|"level")` keeps section scope
  pixel-identical to the historical path (Firefox goldens unchanged); level
  scope clears to black, widens only the far clip plane to the level bounds,
  and lights every draw from its owning section's `light_range` through
  per-section camera/light uniform bind groups — never the active room's
  lights and never a merged global set — proven by a pixel gate in which
  switching the active room in level scope changes 0 of 19,200 pixels.
  SceneV1 materials carry a derived Z1 sky identity (`Material::is_sky`, the
  threshold-zero rule) extended to Mascot placements by cross-build name
  evidence; skies default to hidden in level scope and in board thumbnails
  (interior detail: 314 colors versus the 26-color enclosing sky box) and to
  visible in section scope, with `set_sky_visible` overriding. The public
  level page initially exposed this toggle; as of 2026-08-19 it is fixed to
  whole-level scope, while section scope remains available to internal/native
  renderer probes. The original implementation was verified by WebGPU smoke
  with whole-level foreground coverage 2.5-2.7x the same-vantage single room,
  camera state bit-equal across scope toggles, Firefox WebGL2 goldens 4/4
  unchanged, and 803 workspace tests.

- Completed the modern-engine museum/editor stage (2026-08-13; the editor
  half was withdrawn 2026-08-16). A shared
  `InspectionRuntime` now owns section, viewpoint, canonical camera pose, and
  animation time for the public museum; `LevelPartitions` only describes
  immutable resident GPU primitive/light ranges. The JAR-backed exhibit editor
  resolves exact N70 model and PNG bytes through `stalker-content`, assembles
  all rooms through the existing Rust scene pipeline, runs the same wgpu
  viewer while sharing its `InspectionSession` with inspector and bookmark
  operations, and replaces the canvas safely when changing maps. The
  direct-JAR browser path also exposed and fixed handling of M3G's literal
  no-texture token `none`. Room thumbnails render the real scene pass (color
  plus `Depth32Float`) offscreen with direct RGBA readback; the earlier
  readback failure was Chromium destroying the `GPUDevice` after the first
  canvas present in headless SwiftShader-GL (no shared-image factory for
  WebGPU swapchain usage) — fixed by running the WebGPU Playwright project
  with `--enable-features=Vulkan --use-vulkan=swiftshader`, which also
  revealed that the earlier Chromium WebGPU smoke tests had been passing
  vacuously against a dead device. Browser evidence is now pixel-sensitive
  (distinct-color and foreground-vs-background assertions plus a reviewed
  canary; PNG-length assertions removed). Verified 2026-08-13: 801 workspace
  tests, Firefox WebGL2 goldens 4/4, WebGPU smoke 3/3, and all non-browser
  `just check` steps green; the Chromium WebGL2 SwiftShader project still
  reports no adapter environment-wide (32 tests blocked, zero pixel
  mismatches), so Firefox remains the WebGL2 evidence harness.

- Added the first usable browser exhibit-editor slice (2026-08-12; withdrawn
  2026-08-16) at
  `/museum/editor/`. It requires a user-supplied JAR and keeps its bytes local;
  Rust/WASM imports all recovered levels and exposes the actual room graph,
  connections, cameras, and inspection/render snapshots. The SVG board starts
  from recovered section anchors, supports draggable arrangements and
  multi-map documents, and authors museum-only entries, camera bookmarks,
  annotations, and cross-map portals without modifying level data. Undo/redo,
  strict Rust-side validation, editable JSON, and import/export work. Focused
  Chromium tests load the real N70 JAR, cross from l0 to l1, author metadata,
  validate it, and download the result. The reproducible WASM build was also
  repaired by pinning the crate to the Nix-provided `wasm-bindgen` CLI.

- Started the maintainable modern Rust implementation (2026-08-12) as four
  platform-neutral libraries beside the strict transliteration. The first
  vertical slice imports the user-supplied N70 JAR directly into bounded typed
  arenas, opens any recovered level/section/viewpoint through a read-only
  inspection session, extracts one shared render snapshot, and validates
  museum-only layouts against immutable room data. The path is corpus-tested
  with the real 17-level/395-text-slot N70 archive and compiles into the WASM
  museum API. The content layer also has strict TOML definition tables, a
  compiled typed dialogue DSL plus bounded interpreter, the complete legacy
  text ledger, real Fluent parsing/formatting, release/draft locale gates, and
  pseudo-localization. The engine foundation keeps ECS entities private,
  exposes stable IDs/commands/events/snapshots, pins the faithful schedule,
  and uses a single current save representation with no schema/version or
  migration machinery. `just modern-check` and Linux/Windows/WASM CI gates
  cover the new boundary. Gameplay migration and the exhibit-editor UI remain
  outstanding; see `docs/MODERN_ENGINE_PLAN.md`.

- Closed the complete authored item-interaction denominator for N70
  (2026-08-12). Of the 64 level interactives, exactly 30 use an `ItemId` as
  their trigger: 21 ordinary 101-126 items open the concrete one-item transfer
  screen, while nine 140/146/147 money records apply synchronously. The release
  campaign now accounts for every occurrence. Twenty-eight are reachable from
  retail entry and are driven through ordinary aim/FIRE. Location 9 section 8's
  Hollow and Flash are unreachable because its only forward gate requires
  quest item 127, which location 9 cannot supply. A later graph audit corrected
  two false location-14 classifications: section 2's MONEY_100 continues along
  the forward corridor, and clearing section 6's two enemies awards item 127,
  opening the route to section 8's Enfield and section 7's map switch. The
  campaign now drives that complete authored route without diagnostic section
  positioning. Location 5's unavailable item-129 edge is redundant and blocks
  no room. A corpus fixed-point test locks l9s8 as the sole graph-blocked item
  room. Location 9 section 6 also proves FIRE's
  portal precedence: the Crystal's center aim overlaps a portal, but another
  point in its authored rectangle reaches the item normally. Two real standard-
  merchant sell-downs make capacity without diagnostic inventory mutation;
  later pickups then exhibit both outcomes. The two chain armors, a location-14
  medkit and SEVA are rejected at the carry limit while their corpse records
  still clear; the Groza now fits after the sell-down. The separate exact
  retail/Rust overweight oracle continues to preserve the 349/350 Groza
  rejection ordering. Two independent release runs finish all 162 checkpoints
  through the ending. All 31 N70 oracle scenarios, lineage scenarios, native
  tests, clippy, formatting, ownership, call-graph, reachability and exhaustive
  AST gates remain green. No candidate mismatch was found in this tranche; the
  new findings are shipped level-graph and capacity behavior.
- Closed the authored NPC and merchant denominator for the N70 level corpus
  (2026-08-12). The 64 interactive records contain every speaker code 4-19,
  with speakers 14 and 19 each authored twice, plus merchant tiers 1-3. The
  continuous production campaign now talks through all of those speaker codes
  via their real level entities; the previously missing Wonk (4), Fence (5)
  and Gutalin (11) paths are included, while the programmatic Ghost (20) and
  Radio (21) paths were already present. Fence and Gutalin deliberately take
  their authored decline choices so this coverage does not mutate the selected
  quest/economy branch; Wonk follows his complete linear phase. Shared
  Java-ME/Rust route `09-dialogue` already opens the basic tier-1 merchant and
  completes a buy/sell/reopen cycle. The release campaign now additionally
  opens and exits the real tier-2 merchant at location 6 with its exact ten
  stock items and the tier-3 merchant at location 12 with its exact thirteen,
  then proves both reusable world triggers remain installed. That extension
  finished the ending and MainMenu at 94 checkpoints with no freeze or new
  behavioral mismatch. This closes authored NPC/merchant occurrence coverage;
  exhaustive choice-state behavior remains separately covered by the
  lower-level dialogue oracle rather than being falsely claimed as a single
  campaign route.
- Closed the authored scripted-interaction denominator for the N70 level
  corpus (2026-08-12). Loading all 17 `/lN` files through the production game
  parser finds exactly 64 interactive records. The scripted dispatcher codes
  present in those records are 25, 26 and every value 51-58, each once; code 50
  has no authored N70 occurrence. The continuous campaign now follows the real
  prerequisites and interactions for 25 and 51-58. Trigger 51 required first
  clearing location 5 section 3 for quest item 127, then using the section-2
  entity to receive MONEY_100 plus quest item 128, which opens the authored
  route to trigger 25 in section 11. It also takes the unique trigger-53
  military medkit, trigger-55 field medkit, trigger-57 AK-47 and trigger-54
  Groza corpses, in addition to the already-covered Flash (52), Battery (56)
  and map-only (58) interactions. The shared Java-ME/Rust route already drives
  trigger 26, so every scripted code actually present has production-path
  evidence. That tranche completed 89 checkpoints through the ending in two
  independent runs. Before the later merchant sell-down was added, this search
  found a real retail behavior at the Groza corpse: the branch reached it at
  carry weight 349/350; both recursive
  magazine and weapon additions are rejected, but `ItemTransferScreen` still
  removes the corpse entry, clears trigger 54 and resumes gameplay. A fresh
  Java/Rust screen oracle confirms the same overweight ordering exactly. A
  second new oracle observation drives trigger 51 through FIRE, the live
  nearby-interactive scan and the dispatcher; both sides report consumed FIRE,
  entity 0, money 100, quest item 128, trigger zero and no map unlock. The 31
  N70 scenarios now compare 14,715 observations with zero differences and zero
  unmodelled state.
- Covered the authored trigger-25 Hollow/magazine pickup as one continuous
  production transaction (2026-08-12). The release campaign now follows the
  real location-5 graph: it clears section 6 to earn quest item 128, enters
  section 11 through its authored gate, aims at the real interactive record,
  and opens `InventoryController`/`ItemTransferScreen` through ordinary FIRE
  input. The first transfer adds Hollow while leaving the magazine and trigger
  25 active; the second adds the magazine, empties the pickup array, clears the
  trigger, and resumes gameplay. This raises the continuous campaign to 82
  checkpoints through the final MainMenu. The Java/Rust `screen-state` oracle
  now drives the same two sequential screen keypresses and compares the active
  screen, inventory count and contents, remaining pickup contents, and live
  trigger after each step: 31/31 observations agree with zero unmodelled state.
  The existing progression test and older oracle had covered only a synthetic
  one-item trigger or one isolated confirmation, so neither proved the authored
  two-item lifetime. The only new mismatch found was in the witness: Java's
  `parseDataPack()` had initialized composite sprite tables before constructing
  the inventory screens, while the Rust oracle fixture loaded only fonts/text.
  Initializing the fixture at the same retail boundary lets the real screen
  constructor run; no production behavior change was needed.
- Extended the fresh-install, player-driven Java-ME/Rust village-interaction campaign
  (2026-08-12). Shared route `09-dialogue` traverses the Qplaze splash, sound
  prompt, NEW GAME, complete opening narrative, first portal, two live enemies,
  then backtracks through the occupied portal and collects both overlapping
  `/l0` interactions before map travel. MONEY_25 is selected first; five
  ordinary LEFT frames then select trigger 26, which grants quest item 127 plus
  MONEY_100 and clears itself. A repeat FIRE remains in gameplay and cannot
  award it twice. The route continues through Botanist's authored aim window,
  all five visible dialogue checkpoints, the return to PLAYING, the authored
  basic merchant, both linked
  TradeScreen carousels, a buy/sell round trip, exit and reusable-trigger reopen.
  Two independent passes per runtime are stable. Both sides finish combat at
  health 67 with two defeated enemies and Random state 13473819006317, then
  agree on every asserted location, section, mode, map, health, money and
  inventory state plus quest item 127. Money follows
  `100 -> 125 -> 225 -> 125 -> 175` and inventory count `1 -> 2 -> 1`. All thirteen 2D
  map/dialogue/trade frames are byte-identical; thirteen stable 3D frames meet
  the reviewed structural renderer agreement. The full ratchet is now 70
  compared labels and eight explicit `no-reference`
  labels, with none unstable. The investigation found that the earlier health/RNG
  divergence was not game logic: FreeJ2ME asynchronously delivered FIRE one
  paint later than Rust. A disabled-by-default capture hook now drains the real
  Canvas callback at the gated route boundary while a deterministic substituted
  clock advances exact route time. The trade extension found two more witness
  defects: a synchronously drained screen key could deadlock when its `repaint`
  waited on the serial monitor held by the gated previous paint, and the driver
  incorrectly required every screen key to mutate gameplay-only `InputState`.
  Deterministic repaint publication now uses Display's existing atomic slot and
  callback completion is the delivery proof for every concrete screen. Health,
  money, inventory, quest membership and RNG are route assertions, not log-only
  observations.
  The same work hardened the oracle against an extra
  Rust frame at `shot`, swallowed capture failures, missing labels misreported
  as stable, scoped ratchet erasure, and stale higher-pass directories. Focused
  tool tests lock missing-pass detection and scoped-ratchet preservation.
- Added an independent production-root reachability audit (2026-08-12). The
  original N70 graph is now closed conservatively from the MIDlet lifecycle and
  Canvas device callbacks, including class initialization and class-hierarchy
  virtual dispatch: 446/458 bodies are conservatively reachable and 12 are
  definitely unreachable. Manual receiver/caller review proves seven further
  empty or infeasible virtual/branch bodies retail-dead, for 19 explicit dead
  classifications. On the candidate side the audit builds the actual debug
  `stalker-linux` executable, traces compiler/linker function references from
  `main` plus the nine Bevy systems registered as host callbacks, and resolves
  Rust's cross-crate GOT calls through ELF relocations. **637/650 unique
  callable semantic AST targets are production-root reachable.** The exact 13
  residual targets are hash-locked and classified: nine retail-dead hooks, two
  typed raw-code boundary wrappers whose production callers already hold the
  checked enum, one existing oracle-only constructor fixture, and one live
  closure target represented indirectly by its `Fn` vtable. The audit found no
  new live orphan. The same gate now covers all 101 callable candidate-only
  adapter/fixture targets: 20 host or representation adapters are compiler-
  reachable, all 78 oracle-only callables are excluded from production, and
  three non-production members are explicitly classified (a stream-cursor
  diagnostic, a fixture constructor, and a direct property-boundary wrapper
  whose production replacement is reachable). This caught and fixed a
  lifetime-normalization hole in the audit itself which had hidden six live
  generic `Runtime<'a>` loader adapters. `just port-reachability-check` is part
  of `just check`. This is function-level wiring evidence, not branch
  feasibility or campaign execution coverage.
- Closed the complete N70 external-platform call denominator (2026-08-12): all
  626 unique calls from the 458 reviewed bodies to all 168 CLDC/JDK, LCDUI,
  RMS, MMAPI, and JSR-184 endpoints are now manually manifested. The final
  tranches cover LCDUI images/graphics/fonts, MMAPI volume control, Math,
  Random, Vector, StringBuffer, diagnostics, Java base constructors, String
  equality, and the discarded ArithmeticException artifact. The graph now has
  64 manifests/1,405 semantic edges, with all 734 internal and 442 cross-class
  edges still closed. Erased Object constructors are tied directly to their
  hash-locked method-audit classifications instead of artificial Rust no-ops;
  omitted retail-only stdout/stack traces remain explicit adaptations rather
  than being called equivalent. Manual graphics-state and exception-region
  review found no additional gameplay-state mismatch in this final tranche.
  All 31 N70 oracles, every shared lineage oracle, the continuous 81-checkpoint
  release campaign, 105 audit-tool tests, 777 Rust tests, formatting, clippy,
  ownership, body/declaration, and graph gates pass after closure.
- Completed the full JSR-184 external-call audit (2026-08-12): all 82 unique
  `javax.microedition.m3g` edges made by the 458 reviewed N70 bodies are now
  manually accounted for across retained transforms, section placement,
  camera/recoil/cutscene motion, third-person model construction, enemy
  animation/visibility, lifecycle teardown, sprite crop, and the native draw
  seam. Four new manifests add 71 edges and raise the complete graph to 55
  manifests/1,177 semantic edges, 398/626 external edges and 149/168 endpoints,
  leaving 228 external edges. This pass found another real contract defect:
  the shared Rust `Mesh.setAppearance` silently ignored an invalid submesh,
  while Java throws its bounds exception at that call. The device layer now
  propagates the Java error to all three game callers; a focused behavioral
  case locks it. Retail level-load, enemy-frame, world-mode, recoil, ending and
  geometry oracles already exercise the valid-data paths and remain the
  behavioral evidence behind these structural edges.
- Began the high-risk JSR-184 boundary with the two enemy transform consumers
  (2026-08-12), finding a live semantic/state-owner defect. Java's
  `Node.getTransformTo` returns false for disconnected graphs, leaves the
  caller-supplied `World.scratchTransform` unchanged, and both game callers
  ignore the boolean before copying that persistent object into
  `scratchTransformMatrix`. Rust instead used a temporary returned Transform,
  converted false into an exception, and never updated the declared scratch
  fields even on success. `World.scratch_transform` is now the sole real
  Transform owner rather than a nullness-only placeholder; movement muzzle and
  target-marker paths update it only on success, always copy it into the sole
  matrix, and reuse its previous translation on false exactly like retail. A
  disconnected-graph behavioral case locks the otherwise invisible branch.
  Eleven M3G edges are manifested, bringing the graph to 51 manifests/1,106
  semantic edges, 327/626 external edges and 135/168 endpoints, with 299 edges
  left. The exhaustive body/declaration audit remains green after re-crosswalking
  both methods and the World Transform declaration/initializer.
- Closed the complete resource/parser stream boundary (2026-08-12): 54 calls
  across BitmapFont, PlatformUtil, ResourceManager, World, and Z1MeshLoader now
  have source-position evidence for classpath lookup, stream construction,
  signed/unsigned reads, short reads, skips, big-endian writes, image decode,
  close timing, and caught failures. Manual comparison found two real fidelity
  defects. `DataInputStream.read(byte[])` returned `0` at non-empty EOF instead
  of Java's `-1` (while a zero-length request must still return `0`). More
  importantly, packed font/general PNG reconstruction returned bytes without
  performing Java's immediate `Image.createImage`; malformed images could
  therefore appear successfully loaded until the native presenter decoded
  them later. Both reconstruction functions now validate at the original call
  boundary, and a malformed font atlas demonstrably throws before the atlas
  field assignment while preserving earlier metric assignments. State-free
  closes are explicitly ordered after `objectsLoaded`, before level derived
  passes, and before Z1 vertex-buffer construction. The graph is now 50
  manifests/1,095 semantic edges and covers 316/626 external edges plus
  132/168 endpoints, leaving 310 edges. The complete 458-body/1,350-declaration
  AST audit, focused stream behavior, all game-xlat/corpus tests, and all N70
  and lineage oracles pass.
- Closed the lifecycle, RMS, and persistence-memory-stream platform tranches
  (2026-08-12). The 21-edge MIDlet/Display/Canvas/Thread/Runtime lifecycle
  review found no new mismatch and raised external coverage to 228/626. The
  remaining 13 `RecordStore` edges complete all 16 RMS calls and found four
  real defects: `listRecordStores()`'s specified null result for no stores was
  flattened to an empty vector; DebugScreen reset the profile fields before
  its fallible deletion loop instead of after it; its per-name exception policy
  was incorrectly implemented as aborting the remaining snapshot; and the
  native paint path opened `qpset` on every screen frame even though Java reads
  it only in LoadingScreen's bootstrap arm. The storage backend now has one
  authoritative nullable inventory and open-handle count, so deleting an open
  store fails and skipped Java closes remain observable. The Java recording
  stub had encoded the same empty-array error and is corrected too. The
  `debug-screen` oracle now compares 18/18 results, including the empty-store
  NullPointerException and unchanged profile fields. A further 21-edge review
  accounts for every qpmrsp/qppla byte-array and data-stream call; byte order,
  widths, partial-I/O mutation, and the mid-stream weapon selection were already
  faithful. The graph now has 49 manifests/1,041 semantic edges and covers
  262/626 external edges plus 126/168 endpoints, leaving 364 edges. All 31
  N70 oracles, lineage oracles, the release 81-checkpoint campaign, Java
  preservation, 458-body/1,350-declaration audit, full Rust workspace,
  formatting, clippy, and validator tests pass.
- Established and began closing the external Java-platform call denominator
  (2026-08-12). The 458 audited N70 bodies make 626 unique calls to 168 methods
  outside the game JAR: CLDC/JDK, LCDUI, RMS, MMAPI, and JSR-184. Existing
  manifests already covered 164; the complete 50-edge `java.lang.System`
  tranche raises this to 213/626 edges and 99/168 endpoints, leaving 413
  external edges rather than an undefined "host layer." This audit found one
  real call-timing defect. Java's `World.updateWorld` returns from its three
  loading modes before `updateClocks` reads `System.currentTimeMillis`; Session
  formerly read the clock before calling the translated body, so every loading
  frame made a platform call Java skips. The Clock capability now crosses the
  adapter and `World.updateClocks` performs the read itself at the original
  statement. An instrumented-clock regression requires zero reads for all
  three loading modes and exactly one for PLAYING. All 15 System clock edges,
  eight array-copy edges, and 27 state-free collection requests are manually
  accounted for; GC erasures are explicit evidence-bound adaptations, not
  silent missing calls. All 31 N70 oracle scenarios, lineage scenarios, the
  81-checkpoint campaign, full Rust workspace, structural gates, validator
  tests, formatting, and clippy are green after the repair.
- Completed the exhaustive N70 Java-to-Rust structural audit (2026-08-12).
  Every one of the 458 reviewed executable bodies, all 1,350 fields/globals/
  constants, and all 734 internal bytecode call edges (including all 442
  cross-class edges) now has a checked Rust crosswalk. The call evidence is
  split across 45 manifests containing 936 semantic edges; two Java menu
  `busyWaitMillis(1)` calls are explicit, evidence-bound native adaptations
  because the vsynced presenter supplies pacing without blocking the event
  loop. The final ResourceManager tranche found one real semantic defect:
  Java retains assignments completed before a truncated `qpset` record throws,
  while Rust rejected every record shorter than three bytes before assigning
  anything. Rust now performs the three reads and assignments in Java order.
  The same review removed Session's duplicate RMS replacement implementation;
  production settings, profiles, and saves now use the single `stalker-me`
  implementation with Java's two swallowed exception regions. The remaining
  ResourceManager recursion/stream calls, all 17 ScrollableTextScreen font
  calls, `IntervalTimer.reset -> poll`, and packed-PNG chunk construction were
  faithful. ScrollableTextScreen's Java `wrappedLinesScratch` static is a valid
  method-local Rust allocation: no external consumer exists, the method
  overwrites it before both reads, and its identity never escapes. All 31
  retail/Rust oracle scenarios, the release 81-checkpoint campaign, the full
  Rust workspace suite, audit-validator tests, formatting, and clippy are
  green. This closes the requested N70 body/declaration/call-graph comparison;
  it does not claim that external MIDP/JDK calls, other device lineages, pixel
  fidelity, continuous collision/navigation, or every host scheduling path are
  finished.
- Closed the complete `World.setWorldMode` and radiation call tranche against
  original N70 bytecode (2026-08-12), finding one real production ordering
  defect. Java reads `GameState.currentWeaponSlot` synchronously when entering
  a third-person section transition. Rust formerly queued a parameterless
  equipment event and reread the mutable slot when the Linux host drained it.
  Because `handleGameplayInput` continues after FIRE, a simultaneous later
  weapon-toggle key could change the slot: Java equipped the weapon held when
  the portal was entered, while Rust equipped the newer weapon. The transition
  entry now requires an explicit slot snapshot, the event carries that `i8`,
  and the host consumes it without rereading GameState; the ordinary wrapper
  rejects `SUBLEVEL_CONNECTION` so this cannot silently regress. The remaining
  mode effects use the live synchronous adapter where their production paths
  can fail, and radiation still sets its active flag before `applyDamage`,
  preserving hit-sound suppression. A nine-edge/three-sequence manifest raises
  coverage to 40 manifests/893 semantic edges, 691/734 internal and 423/442
  cross-class edges. All 31 oracle scenarios, 458 body/1,350 declaration
  crosswalks, the workspace suite, and the release 81-checkpoint campaign are
  green. The old oracle missed the defect because its transition fixture kept
  the third-person equipment branch false; ordinary campaign input never
  presses portal entry and weapon toggle simultaneously.
- Closed the complete camera-install and aim-geometry call cluster against the
  N70 Java body graph (2026-08-12). The review found a real structural
  transliteration defect hidden by coincident output: Java
  `configureCameraAndAimBounds` builds its orientation-sign ray with
  `viewpointZ - 10.0f`, while Rust reused a candidate-only `1.0` probe from
  `computeSectionFacingYaw`. Both positive collinear rays normally produce the
  same sign, so the 177-field camera oracle and complete campaign stayed green;
  the operations were nevertheless not the same. Rust now carries the exact
  local `10.0` expression and no shared probe mirror. The AST gate itself now
  dependency-closes candidate-only same-module constants per Java body, rather
  than accepting a constant merely because some other body reviewed its
  declaration once. The pass bound nine previously implicit constant uses
  (audio volume, framed prompt roles, menu step/anchor and the connection
  sentinel) and reports zero unbound dependencies. A new 37-edge manifest
  covers camera creation/projection/scene publication, all eight internal
  camera-install calls, the three aim solvers and their geometry/trig chain.
  The graph is now 39 manifests/884 semantic edges, covering 682/734 reviewed
  internal and 419/442 cross-class N70 edges. The 458-body/1,350-declaration
  audit, 177-field camera oracle and live 81-checkpoint campaign are green.
- Drove a fresh Russian N70 game through the complete campaign and ending in
  one composed native session (2026-08-12). The 81 checkpoints begin
  at the real two-paint Qplaze splash and sound prompt, select NEW GAME, enter
  the opening level through its live portal, defeat enemies through FIRE and
  the accuracy roll, earn each transient map, travel through the actual map UI
  and autosave/load boundary, choose every required dialogue branch, transfer
  the Battery through `ItemTransferScreen`, activate both radio phases, equip
  the earned mercenary overalls through the pause menu and `EquipmentScreen`,
  enter location 16 through Kobold, traverse the ending portal, and wait through
  the Ghost ending back to `MainMenu`. It assigns no quest phase, unlock,
  reward, inventory result, equipment result or ending flag. One initial seed
  makes Java's shared RNG sequence reproducible, but enemy promotion, hostile
  hits and player accuracy consume it continuously; it is not reset per enemy
  or shot. Enemy and interactive targets use only authored yaw/pitch followed
  by ordinary translated scans. Section changes now use the real authored
  graph: FIRE selects forward viewpoints, digit 0 uses Java's occupied-viewpoint
  backtrack action, and ordinary frames execute the turn/path/finalize/load
  state machine. A later graph audit removed the final diagnostic section
  position: location 14's ungated corridor reaches section 6, whose two-enemy
  clear awards item 127; that key then opens section 5's edge to the Enfield
  and map room. The campaign now traverses the complete l14 route using only
  ordinary input. Continuous player navigation is therefore proved across the
  whole campaign; l9s8 remains the separate graph-blocked stash room.

  The composed path found a real call-order defect invisible to the direct
  combat oracle. Java calls `recordEnemyDefeat()` synchronously inside
  `fireWeapon`; Rust formerly queued a host effect and consumed it only after
  the whole `GameState.update`, whose later `acquireEnemyAim()` had already
  replaced `aimedEnemyIndex` with `-100`. A successful shot consequently
  reached defeat bookkeeping with the sentinel and was swallowed at the frame
  exception boundary, so enemies could never die in live play. `fire_weapon`
  now calls the translated defeat transaction directly before returning,
  including marker, XP and last-enemy item awards. The obsolete
  `RecordEnemyDefeat` and `AwardLevelCompletionItems` effect variants and the
  latter's consumer-with-no-producer were removed. Removing the interactive
  aim pin then exposed three fights the earlier journey had illegally bypassed:
  the Battery, Manikovskiy and map-trigger-58 sections contain three, three and
  two enemies respectively, and Java suppresses interaction while a visible
  enemy remains in an uncleared section. The campaign now wins those fights
  before the normal scan can reach the entity. A production action/effect/
  command variant sweep found no second orphaned seam. All 458 method bodies,
  1,350 declarations, 667 state owners, 38 call-graph manifests/847 semantic
  edges, 31 N70 oracle scenarios, shared lineage scenarios, 518 translation/
  host tests, formatting and clippy are clean after the repair.

  Removing the per-shot RNG reseed then exposed a route error rather than a
  damage transliteration error: the first six seconds of the ending intentionally
  leave five enemies active, suppress all gameplay input, and permit hostile
  damage until `endingCutsceneSecondPhase`. The campaign had earned item 112
  from Muzzle but never used the Equipment screen, so it entered with zero bullet
  defence and died under the continuous seed-0 sequence. It now navigates the
  real pause menu, selects the mercenary overalls in the carousel, equips them,
  observes bullet defence rise to 25%, and survives to Ghost without changing
  health, damage, cutscene or RNG state directly.

  That investigation also found a defect in the named Java specification.
  JADX reconstructed `World.updateEnemyRuntime`'s ending-only byte loop as an
  infinite `while (true)`, and Rust carried a comment claiming its terminating
  loop was an intentional divergence. Original `ah.I` bytecode offsets 465-541
  contain `if_icmpge 544`, and the immutable CFR snapshot reconstructs the same
  terminating loop. Canonical `World.java`, the manual AST crosswalk and the
  Rust provenance comment now reflect the bytecode. The 458/458 body audit,
  1,350/1,350 declaration audit, 667-owner check, 847-edge call graphs, all 31
  N70 oracle scenarios, every shared lineage scenario, all 518 translation/host
  tests, formatting and clippy are green after the correction.
- Swept all 91 authored N70 sections and all 147 non-dead outgoing portals
  through deterministic native gameplay diagnostics (2026-08-12). The section
  pass enters the exact `finishSublevelConnection -> FINALIZE -> updateWorld ->
  loadSublevelRuntime` transaction; the portal pass additionally starts at an
  authored arrival viewpoint, calls the translated `tryEnterAdjacentLevel`,
  advances the recovered turn and both camera-path legs, and lets the ordinary
  frame loop finalize and render the destination. It bypasses only the cleared-
  enemy eligibility guard. Every destination produced pixels with zero missing
  geometry, unresolved meshes or unresolved textures. This found a real ending
  defect on location 16's section-10-to-section-6 portal. Java evaluates
  `GameplayScreen.updateAndRenderFrame`'s outer mode condition while the mode is
  FINALIZE; `World.updateWorld` then enters DIALOGUE, but Java still makes the
  already-selected `World.drawWorld` call, whose nested guard permits DIALOGUE.
  Rust re-derived the outer condition from that post-update DIALOGUE value and
  retained the preceding frame instead. `Session::gameplay_frame` now carries
  the pre-update `frameWorldMode` through the compositor while `drawWorld`
  continues to inspect the live post-update owner. The ending portal now draws
  38,885 pixels. `playing-frame.toml` locks both decision points and their
  order; no new behavioral test was added. All 31 JVM/Rust oracle scenarios,
  176 existing Linux tests, clippy, the 458-body/1,350-declaration audit, the
  667-field ownership gate and all 38 call-graph manifests remain clean.
- Replayed all nine shared Java-ME/native routes twice (52 labelled frames) and
  manually checked every label against the native active-screen/Hud record
  (2026-08-12). This found a false-green route rather than a port defect:
  `02-menu-screens` used SOFT_LEFT to leave `InformationScreen`, but original
  `InformationScreen.keyPressed` handles only SOFT_RIGHT. Its alleged
  `about-open` and `exit-confirmation` frames were therefore unchanged Help
  frames on both runtimes and compared byte-identically for the wrong reason.
  The shared route now uses each screen's actual soft key; it reaches the real
  About context and ConfirmationDialog on both sides, and both frames are still
  byte-identical. Fresh pinned-emulator captures reproduced four small image-
  ratchet movements, all confined to the seven-frame wall-clock-driven list
  cursor; the exact Java/Rust cursor-timer and sprite-call oracle remains
  clean. The reviewed image ratchet now reflects the fresh stable two-pass
  captures, with 44 comparable labels, eight explicitly reference-inadequate
  3D labels and zero unstable labels on either runtime.
- Swept all 17 N70 locations through the real native cold-load, scene walk and
  CPU-render path (2026-08-12). Every location now reports zero missing
  geometry, zero unresolved meshes, zero unresolved textures and a non-empty
  framebuffer. The sweep found that `WorldGeometry.unresolved_meshes` falsely
  counted a valid mesh when every decoded triangle was clipped behind the
  active camera; locations 4, 6 and 13 therefore appeared to have one, two and
  three load holes respectively. The report now distinguishes
  `fully_clipped_meshes` from genuine decode failures. It also exposed that the
  one-frame `--renderer=cpu` diagnostic still used the wall clock, so enemy
  initialization and the geometry report varied between identical processes
  even when the final pixels happened to agree. CPU diagnostics now install a
  virtual clock before direct-level bootstrap; four independent location-13
  runs agree exactly. Windowed gameplay retains the recovered wall clock, and
  scripted captures retain their route-declared virtual timeline. This found
  no Java/Rust location-load mismatch; it repaired misleading native evidence
  that would have sent later audits toward nonexistent loader defects.
- Collected all 41 JARs, 41 JADs, and five ZIP distributions under
  `_originals/`; the inventory, catalog, and decompiler tools read from there.
- Added a reproducible Nix development shell for Java analysis, Rust/native
  port development, archive inspection, and resource/database work.
- Inventoried the initial E60 ZIP, E61 JAR, and E61 JAD.
- Confirmed all archives identify the game as `Stalker`, vendor `Qplaze`,
  version `1.1.0`, CLDC 1.0/MIDP 1.0.
- Confirmed Java class format 45.3 and heavy identifier obfuscation.
- Successfully decompiled all 35 classes of the E61 build with CFR 0.152.
- Identified Java ME dependencies: LCDUI, RMS, MMAPI audio/vibration, and (for
  the Nokia/high-end lineage) JSR-184 Mobile 3D Graphics.
- Classified 47 discovered payload instances as 45 unique JAR payloads before
  duplicate cleanup.
- Moved the accidental byte-for-byte copy `nokia-n70_ru(1).jar` out of the
  workspace after verifying it matched `nokia-n70_ru.jar` by SHA-256.
- Kept `motorola-e1000_ru.jar` and `motorola-razr-v3x_ru.jar`: the JAR bytes
  are identical, but they are intentional device aliases with separate JADs.
- Closed the enemy half of the playable slice (2026-08-04):
  `initializeEnemyRuntime`, `animateEnemyDeath` and `updateEnemyTargetMarker`
  are transliterated and wired; `resolveHostileAttack` runs as
  `GameState.update`'s third tail statement; the damage window, defeat
  bookkeeping, kill awards, radiation ticks and `updateM3gAnimations` all run
  in the live frame loop. `stalker-me` now evaluates M3G animation
  (controllers/tracks/keyframes with an animated-pose overlay), so placed
  characters hold their registry poses -- the `/l0` corpses lie at the 2000 ms
  frame -- and `world_render` draws scaled `Sprite3D` billboards, fires and
  combat sprites. Covered by the `enemy-combat-frames` oracle scenario (1,441
  byte-exact fields over 60 live frames), the seeded `level-load` enemy stage,
  `stalker-me/tests/animation_evaluation.rs`, and
  `progression.rs::section_one_enemies_fight_back`. The java-me agreement was
  re-recorded after review: the port now draws sprites FreeJ2ME-Plus does not
  implement, and poses now match the emulator's evaluated animation. See
  `docs/PORT_PROGRESS.md`, "The enemy runtime, run for real".

- Audited the complete live `World.loadSublevelRuntime` boundary (2026-08-09).
  A new ordered call-graph manifest locks the finalizing-mode caller, all eight
  distinct original callees, and the fourteen-call stage/counter sequence; the
  graph now covers 164/734 reviewed internal and 100/442 cross-class N70 edges.
  The actual `/l0` 0-to-1 walk requires the authored environment, lights,
  scenery, prop, enemies, camera, 16 combined loading-counter advances and a
  changed framebuffer, while the `/l1` journey observes the otherwise-empty
  interactive stage. No behavioral mismatch was found and `level-load` remains
  exact over 185 fields plus scene/geometry digests. The audit did remove three
  mutable copy-in/copy-out host adapters: enemy damage/ending/quest state and
  kill XP now flow through the sole `GameState`. The ownership gate has been
  extended beyond persistent structs to reject that scalar round-trip pattern
  in production source and currently reports zero instances. The same audit
  removed the older pure `level_parse` counter abstraction and its false-green
  unit: neither was compared to Java or used by production. The authoritative
  live path advances nine times, including `loadCombatEffectSprites`' internal
  call, and is now guarded by the state oracle, ordered graph and player route.
  A nested manifest checks all nine distinct direct calls across
  `instantiateSublevelRuntime` and `loadCombatEffectSprites`; the real section
  transition additionally proves both combat sprites are reused, attached and
  retain the recovered target-marker scale.

- Audited the nested `World.createRuntimeObject` boundary (2026-08-09). Its
  manifest binds all 15 runtime-affecting direct bytecode calls to the live Rust
  resource, character and scene operations, bringing the graph to 18
  manifests/232 semantic entries and 171/734 reviewed internal plus 106/442
  cross-class N70 edges. `level-load` now runs real locations 1, 2, 3 and 5 and
  derives concrete dispatch witnesses from populated scenery, interactive,
  enemy, prop and light slots; all 196 fields and scene digests agree, raising
  the 31-scenario N70 denominator to 14,675 exact observations. The unused
  `level_parse::RuntimeObjectEffect` duplicate and its seven self-confirming
  tests were removed. Live-method tests now cover the no-op `UNUSED` path, the
  retail cached-mesh `0.1` scale defect and the enemy-loading short circuit.
  No production mismatch was found; the defect was test architecture that
  could not observe drift in the actual dispatcher.

- Audited both `CharacterModelFactory` constructors and their weapon/body-skin
  helpers (2026-08-09). A 37-edge manifest binds every runtime-affecting direct
  bytecode call to the live template loader and scene arenas, bringing the
  graph to 19 manifests/269 entries and 176/734 reviewed internal plus 108/442
  cross-class N70 edges. The four-location oracle now observes group children,
  visibility, animation and the Java reference invariant that all twelve body
  meshes share one newly allocated appearance; all 200 level-load fields agree
  and the N70 total is 14,679 exact observations. Real-archive tests cover
  location 2 enemy groups and all five location 1 speakers, including hidden
  anchors/light, registry attachments, animation units, shared textured
  material and `REPLACE` blending. The audit found no port mismatch, but did
  pin a shipped warm-load oddity: retained enemy group zero accumulates one
  additional weapon mesh per location, which the port preserves.

- Audited all of `Z1MeshLoader`'s texture-cache, sprite and Z1 construction
  boundaries (2026-08-09). Two manifests cover 73 direct/runtime caller edges,
  bringing the graph to 21 manifests/342 entries and 181/734 reviewed internal
  plus 110/442 cross-class N70 edges. The four-location Java/Rust oracle now
  compares cache-slot lifecycle, reachable exact-reference binding counts and
  cross-location texture identity; all 204 level-load fields and 14,683 total
  N70 observations agree. A real-archive warm-load test locks the retail cache
  oddities: the reset cursor recreates `texobj1/2` on location 2 before later
  loads reuse them, while uncleared marks retain unbound sky/fire textures.
  The existing game-loader-versus-analysis-parser test continues to compare
  complete arrays, submeshes, materials, textures, flags and scale over all 63
  unique Z1 blobs. No candidate mismatch was found.

- Audited `Application.initializeScreens`, `refreshCurrentScreen` and
  `forceShowScreen` (2026-08-09). The new structure witness found that Rust
  initialized `SaveSlotScreen` even though retail's exact eight-call list does
  not; this populated an inherited back-route table that remains null on N70.
  Constructor-only and initialized route state are now distinct for
  ConfirmationDialog, PlayerNameScreen and InformationScreen, the six late
  screen objects are rebuilt at their retail construction boundary, and the
  SaveSlot initializer is absent. `screen-router` first failed on that single
  discriminating field and is now exact at 2,032 observations; all 31 N70
  scenarios total 14,694 exact fields. A four-edge manifest plus an ordered
  eight-call sequence brings the graph to 22 manifests/346 entries and
  185/734 reviewed internal plus 113/442 cross-class edges. This was a real
  structural mismatch, not a demonstrated player-visible route failure: the
  subclass overrides normally keep the invented table unread.

- Audited the complete ConfirmationDialog/FramedScreen/PlayerNameScreen
  inheritance boundary (2026-08-09). A new unloaded-font oracle witness found
  that Rust eagerly copied alphabet text record 60 for every player-name key,
  while retail reads it only for FIRE/RIGHT/DOWN: SOFT_LEFT therefore
  backspaced `1 -> 0` in Java but panicked and stayed at `1` in Rust. Font
  access now remains inside the original switch arms, including the full-name
  FIRE return before both the read and repaint. `screen-router` is exact at
  2,035 fields and all 31 N70 scenarios total 14,697 exact observations. The
  forced-profile native test now proves the private screen's complete draw list
  reaches changed pixels with no unresolved images before continuing to exact
  `qppla` persistence. Thirteen inherited/override edges bring the graph to 23
  manifests/359 entries and 198/734 reviewed internal plus 126/442 cross-class
  edges.

- Transliterated the omitted `EmptySceneScreen.render` body (2026-08-09).
  N70 constructs it in inventory contexts 0, 1, 2 and 4 even though no retail
  menu destination selects those slots. A new forced-context `framed-render`
  witness failed before the fix on all four fields—92 retail calls versus the
  controller's two-call black clear in Rust—and is now exact over 344 fields.
  All 31 N70 scenarios total 14,701 exact observations. The native forced route
  requires the dialog frame and centered LCDUI `"Empty scene"` literal to
  survive replay into changed, non-black pixels with no unresolved assets,
  then drives SOFT_RIGHT back to the pause menu. The controller's eight-child
  initializer dispatch is explicit despite its empty leaf bodies, and an
  eight-edge manifest brings the graph to 24 manifests/367 entries and
  206/734 reviewed internal plus 134/442 cross-class edges.

- Wired the world-interaction layer (2026-08-04, hardened 2026-08-09): `dispatchWorldEntityInteraction`
  and all eighteen speakers' `advanceDialogue` are transliterated and driven, so
  bodies are searchable, merchants trade, and conversations run and pay out
  their map unlocks, items and money. Every `Hud.render` branch now draws.
  Three play-reported freezes traced to structural failures outside the
  transliterated method bodies: duplicated
  Java statics could desynchronise, and function-level oracles could bypass the
  production call path. Persistent mirrors have now been removed: `World`
  solely owns mode, pause, camera/aim and clocks; `GameState` solely owns map,
  dialogue and weapon-animation fields; Hud reads frame-local borrowed/derived
  inputs. `port-state-ownership-check` guards 21 high-risk statics. The
  `npc-dialogue` call-graph manifest checks 15 reviewed original bytecode edges
  against explicit live Rust hops, including the host effect adapter and final
  framebuffer composition. It also forbids the candidate-only
  `render_frame -> frame_faults_without_world` edge. The
  renderer no longer rebuilds a missing dialogue cache and therefore cannot
  conceal a missing `beginDialogue -> initializeDialogueText` edge. A second
  live defect stranded `setWorldMode(DIALOGUE)`'s UI-image load because the new
  mode skips world updates; effects are now drained synchronously after input,
  before dispatching that mode. A final live retest exposed a separate
  Rust-only frame defect: production called an oracle-fixture helper that
  invents `InGameStateUpdate` for an intentionally uninitialised dialogue.
  Every real DIALOGUE frame therefore built the correct HUD calls and then
  discarded them, retaining the previous world pixels. Production now injects
  no synthetic fault; only tests can request an explicit fault location.
  Covered by
  `every_speaker_and_phase_can_be_talked_through` (all speakers/phases against
  the real archive), `the_live_npc_call_path_builds_the_dialogue_cache`, the
  actual-FIRE `/l1` speaker sweep, the atlas-eviction Botanist regression
  (which now requires `HudRender` and changed framebuffer pixels), and
  the call-graph and ownership gates. The unresponsive
  seconds during map travel are **not** a defect: `handleMapTravelInput`
  returns early while the marker walks for `1000 * distance / 30` ms, exactly
  as the device does.
- Restored synchronous inventory-description auto-scroll resets (2026-08-09).
  Java mutates the sole `ScrollableTextScreen` state at entry to carousel
  activation/key handling and transfer/trade panel switching; Rust had copied
  that event through two pending booleans and applied it one repaint late. A
  new pre-paint oracle witness exposed three differences (`0/0/true` versus
  `777/888/false`). Both mirrors are removed, the injected clock and mutable
  description owner reach the original call sites directly, and
  `framed-render` is exact over 347 observations. The live merchant test presses
  UP through the production screen router and observes the 10,321 ms reset
  before a frame. Four new graph edges bring the inventory manifests to the
  reviewed synchronous call boundary.
- Removed the native host's second implementation of
  `World.advanceWorldMode(PLAYING)`. Every mode now enters the transliterated
  dispatcher, whose seven ordered gameplay calls cross one exhaustive effect
  adapter; the wildcard that could silently retain an unhandled call is gone.
  `playing-frame.toml` ties all seven original `ah.B` bytecode edges to the
  production session. Nine reviewed call-graph manifests now cover 84 semantic
  edges plus four forbidden extra edges: native production may call neither
  `frame_faults_without_world` nor the world-free `combat::update_frame` oracle
  entry point, and session construction may neither preload a location nor seed
  NEW GAME state.
- Recovered the startup splash deadline on the live path (2026-08-09).
  Original bytecode constructs `IntervalTimer(false, 3000)` and first polls it
  at the tail of `LoadingScreen.bootstrapResourcesAndScreens`; because the
  timer uses `now > deadline`, exactly 3000 ms still waits. Rust had discarded
  the timer and installed the sound prompt on paint two immediately. The port
  now draws exactly two splash paints, performs bootstrap, arms the original
  timer state after that work, retains paint two through 3000 ms, and routes at
  3001 ms. A live play report then exposed that the first adapter was complete
  only inside `Session`: the window consumed the bootstrap repaint and never
  re-entered the suspended timer poll. The production scheduler now resumes
  that continuation directly from the timer's sole state when its strict
  deadline passes, without adding a duplicate phase flag or repaint request.
  The window explicitly uses Bevy's game update policy, guarded as continuous
  while focused and a 60 Hz wake while unfocused, so the deadline does not need
  an input event to become observable.
  The `framed-render` oracle pins the 3000 ms constant, the boot graph follows
  both the initial and resumed poll, and a host-level regression composes the
  real repaint cursor, `Session`, virtual clock and final sound-confirmation
  route. An audit of canonical N70 blocking calls found no second split
  continuation: its only other `Thread.yield()` is the tail of
  `GameCanvas.paint`.
- Restored the first-location lifecycle (2026-08-09). `new Application()` now
  constructs only the empty World and LoadingScreen; it does not load `/l0`,
  reset inventory, materialize HUD images, or consume the renderer's cold-start
  branch. NEW GAME follows the original synchronous order --
  `setWorldMode(UNINITIALIZED)` then `resetForNewGame` -- and the next two
  gameplay frames drive `LOAD_REQUESTED -> LOAD_LOCATION -> loadLocation(0)`
  before opening the narrative. The ordinary constructor test requires one
  empty scene node, no camera, no load log/textures and unloaded Hud resources;
  the player route then requires a real cold load. `--gameplay` and
  `--location` remain explicit diagnostics and bootstrap/reset/load their chosen
  location themselves rather than relying on hidden constructor state. The boot
  graph pins both original NEW GAME calls and forbids both constructor-only
  substitutions. The nine-route frame matrix remains unchanged and stable.
- Wired the native application/canvas lifecycle (2026-08-09). Bevy
  `AppLifecycle::WillSuspend/WillResume` now reaches the transliterated MIDlet
  `pauseApp/startApp`; primary-window occlusion reaches the distinct Canvas
  `hideNotify/showNotify`; and a primary-window close runs `destroyApp` and
  flushes its exact three-byte `qpset` record before Bevy despawns the window.
  Desktop focus changes deliberately do not impersonate Canvas visibility.
  This audit found a live substituted value: `Session::gameplay_frame` passed
  `false` for `resumeRepaintPending`, and had already run `GameState.update`
  before the compositor could retain the frame. The recovered guard now runs
  first, so Bevy's final pre-suspend update changes neither simulation time nor
  framebuffer; later host systems also refuse input/paint while hidden or after
  destruction, so the same Bevy update cannot re-latch a cleared key. A real
  Bevy-message acceptance covers suspend/resume,
  occlude/reveal and close-to-RMS; `application-lifecycle.toml` adds eight
  original-to-production edges.
- Completed the N70 profile-screen virtual path without making its dead UI
  reachable (2026-08-09). The archive constructs `PlayerNameScreen` and
  `SaveSlotScreen`, and `GameCanvas` has distinct raw/normalised dispatch for
  them, but no main-menu, confirmation or list destination table installs
  either object. Rust had nevertheless dropped PlayerName input, sent SaveSlot
  to its inert zero-text-id base handler, and reduced
  `ResourceManager.savePlayerProfiles` to a counter. Forced-screen oracle paths
  now match the existing Java methods exactly: typing appends encoded glyphs,
  SaveSlot selects before resuming, Loading context 5 emits the byte-exact
  `qppla` stream, and capacity activation deletes `qpmrsp`, compacts the oldest
  profile and rewrites the survivors in order. `screen-router` compares 2,019
  fields with zero differences; a native RMS test crosses raw host input,
  LoadingScreen and disk persistence; `profile-screens.toml` locks ten original
  bytecode edges. No retail destination was added.
- Completed the route-less N70 `DebugScreen` through the native host
  (2026-08-09). `Application` and `GameplayScreen` now register the shipped
  `"players"`/`"timers"` objects in order; GameCanvas delivers raw keys to the
  concrete active instance; chooser/page rendering replays `drawString` into a
  deterministic platform system font; and raw digit zero snapshots and deletes
  every RMS store before resetting both profile fields. No destination table
  exposes the developer screen, so oracle and behavior tests force the existing
  object rather than inventing a menu route. The `debug-screen` oracle compares
  15/15 results with zero differences or unmodelled state, including both draw
  lists and the normalized-STAR trap. The native acceptance requires visible
  text pixels, selects `"timers"` via desktop input, and wipes four filesystem
  stores. `debug-screen.toml` adds 12 original-to-production edges, bringing
  the graph total at that stage to eight manifests/77 edges.
- Connected the retained M3G lighting state to native gameplay pixels
  (2026-08-09). `world_render` now gathers enabled ambient, directional, omni
  and spot lights; composes their transforms; consumes animated colour and
  intensity; and evaluates JSR-184 Material emissive/ambient/diffuse/specular,
  attenuation, spot, vertex-colour tracking, flat/smooth and two-sided rules
  per vertex. Null Material remains explicitly unlit. The M3G loader now
  retains `Node.scope`; both light/mesh influence and active-camera visibility
  apply the non-zero mask intersection rule. The independent device/analysis
  differential compares all 12 corpus lights and every decoded node scope;
  corpus guards pin all shipped scopes to all-bits and specular colours to
  black. Synthetic units cover the general branches the corpus does not use,
  while a real `/l0` NEW GAME canary proves that disabling retained lights
  changes submitted colours and the final framebuffer without changing
  geometry. `native-lighting.toml` adds seven construction/consumer edges,
  bringing the production graph to nine manifests/84 edges. FreeJ2ME-Plus has
  no lighting, so the cross-runtime 3D suite remains structural rather than
  falsely treating its unlit pixels as a reference.
- Connected canonical `AudioManager` behavior to the native MMAPI-shaped
  runtime (2026-08-09). Session construction now creates and realizes the exact
  six N70 players in `GameCanvas` order, prefetches only AMR, and applies the
  recovered volume/start/stop/rewind/vibration calls to the shared player arena
  and host adapters. The `audio-manager` oracle compares 11/11 observations
  with zero differences, and a real sound-confirmation progression test proves
  that menu playback reaches the backend with no queued operation stranded.
  `audio-runtime.toml` adds 14 construction/consumer edges, bringing the graph
  to ten manifests/98 edges. At that stage the backend recorded operations
  deterministically; the later native-audio slice below closes audible decoder
  output while preserving that trace.
- Connected the windowed MMAPI endpoint to desktop audio decoders
  (2026-08-09). `TracedAudioBackend` keeps stable deterministic events and maps
  them onto an optional `DesktopAudioBackend`; only Bevy production selects the
  output side. The backend extracts the exact same-archive resources, runs
  TiMidity for MIDI and FFplay for AMR with the recovered volume, implements
  rewind by restarting at time zero, and kills/reaps children plus temporary
  files on teardown. Tests pin MIME routing, command flags, extracted bytes and
  non-identical backend handles without spawning processes; real-resource
  decoder probes accept both shipped formats. The audio call-graph gate forbids
  the windowed host from selecting the silent constructor. Actual waveform and
  handset-speaker equivalence are not claimed.
- Made the native game loop consume LCDUI repaint requests (2026-08-09).
  Bevy previously called `Session::frame()` on every update even when the game
  had not called `Canvas.repaint`, adding a host-only scheduler that could run
  static and transition screens extra times. `GameplayScreen.render` now
  schedules its exact successor, while the host coalesces request batches and
  acknowledges a batch before paint so a request made during paint remains
  pending. With no request it only re-presents retained pixels. Focused tests
  lock both halves; `playing-frame.toml` now covers the original request and
  host-consumer chain, bringing the production graph at that stage to ten manifests/104
  semantic edges without adding a Java-state mirror.
- Replaced the pause-menu Journal's native empty-list stub with the already
  translated `GameState.rebuildAvailableMapLocations` (2026-08-09). Opening the
  real menu now computes both 13-entry backing arrays before activation, so
  unlocked missions make row 6 live and render in the Journal. A player-route
  test presses the left soft key, checks location 3/text 354, navigates the
  skipped pause row and opens the record. The `progression` oracle separately
  compares the private Java method with Rust across a discriminating map case,
  now 193/193 exact fields. The audit also corrected a false
  semantic label in `npc-dialogue.toml`: raw `g.l -> g.m` is this rebuild, not
  `advanceDialogue`; dialogue uses `g.l -> g.q -> g.p`. The corrected and split
  edges bring the ten manifests to 106 semantic edges. The validator now
  resolves every internal endpoint through the reviewed N70 Tiny mapping and
  rejects a manifest whose human semantic label names a different method, so a
  raw-but-misinterpreted edge can no longer satisfy the gate.
- Closed the live merchant/item-transfer screen boundary (2026-08-09). The
  existing arithmetic oracle proved `buyItem`/`sellItem` only when called
  directly; the strengthened `screen-state` oracle now drives the original
  `TradeScreen.keyPressed` across both panels, both confirm keys and affordable/
  unaffordable buys, comparing exact balance, count, weight and array shifts.
  This audit found its older transfer fixture had populated slot two without
  raising `inventoryItemCount` above one, so its claimed removal branch was
  unreachable on both sides; the corrected fixture now exercises it and all 29
  trace fields remain exact. Native tests press FIRE on an actual `/l1`
  merchant to buy, sell, render, exit and preserve the reusable trigger, and
  drive a single-item transfer through trigger clearing, UI release and resumed
  Gameplay. `inventory-exchange.toml` ties 20 original edges to those live
  adapters, bringing the current graph to eleven manifests/126 semantic edges.
- Closed the live Equipment/Character boundary (2026-08-09). The location-10
  map pickup now threads `World.currentLocationId` into the translated
  inventory method, preserving the retail radio special case instead of the
  adapter's former hard-coded location zero. Unequipping or selling a scoped
  rifle now propagates `selectWeaponSlot`'s Java-direct camera reset through one
  shared transient InventoryController event and restores the live projection
  from 12 to 50 degrees; the ownership ledger confirms this is not a persistent
  mirror. Real Equipment and `/l1` Trade routes cover both callers. The audit
  deliberately preserves the neighboring retail right-soft defect, whose only
  caller clears the zoom flag before its guarded projection reset. The retail
  `screen-state` oracle drives
  `CharacterScreen.keyPressed` for every attribute and both activation keys at
  30/30 exact fields, and the repaired fixture explicitly restores the
  100-slot inventory precondition. `inventory-panels.toml` adds 18 reviewed
  edges and qualified Rust-impl resolution. The follow-up reverse-caller audit
  found that New Game and Load Game bypass InventoryController while still
  reaching `selectWeaponSlot`: both cleared the sole zoom flag but discarded
  its camera reset. Same-process live tests now scope the retained camera,
  return through the recovered menu teardown, and exercise the real New Game
  and saved-game Load rows; both restore 12 degrees to 50. `boot.toml` covers
  the two additional original chains, bringing the production graph to twelve
  manifests/150 semantic entries and the native progression suite to 29
  routes. The validator now makes the incomplete denominator explicit: those
  manifests cover 112/734 unique reviewed internal N70 edges and 73/442
  cross-class edges. A machine-readable uncovered-edge report prevents the
  curated scenario count from being mistaken for whole-call-graph coverage.
- Audited the six previously unmanifested callees in the live tail of
  `GameState.update` (2026-08-09). The translated save/mode/audio/level/aim/
  hostile-attack calls were all already wired; no production mismatch was
  found, but earlier behavior tests stopped at intermediate state. Map arrival
  now decodes record one from the real `qpmrsp` store, a live weapon-switch
  frame proves level-up and `Started(3)` at the MMAPI backend, and the first
  naturally opened enemy damage window is seeded at its frame boundary and
  must reach health, the HUD overlay, sound and vibration. Audio endpoint tests
  accept the visible fresh-boot sound prompt instead of patching an internal
  flag. `game-state-update.toml` adds the six update edges, four descendant
  hostile-hit edges and their adapter hops: thirteen manifests/160 semantic
  entries now cover 122/734 reviewed internal and 80/442 cross-class N70
  edges. The native progression suite is 30/30;
  all 30 N70 oracle scenarios, the lineage sweep, ownership and graph gates
  remain green.
- Completed the direct-call and live-endpoint audit of
  `GameState.handleGameplayInput` (2026-08-09). A new paired oracle covers ten
  trace groups across mode guards, pause, rotations, fire, reload, scope,
  healing priority, toggle, narrative and STAR, byte-exact on both sides. The
  comparator now enforces the recorded shared-field denominator as well as the
  unmodelled budget, so equal retail/candidate observation loss fails; the
  current total is 31 N70 scenarios/14,658 shared fields with zero differences
  or omissions, plus the four-lineage data sweep. A live native route proves
  weapon keys reach the actual camera, MMAPI, inventory, recoil and framebuffer
  while retaining the two recovered narrow-projection quirks. The bytecode
  inventory found a real host mismatch: the pause arm reused its boot-time
  `InventoryController` and simplified away the explicit `requestRepaint`.
  It now constructs a fresh controller, drops stale child/carousel state and
  preserves both application calls. `gameplay-input.toml` covers all 25 direct
  calls (22 reviewed plus constructor/clock/Camera); the production graph is 14
  manifests/185 entries covering 141/734 unique reviewed internal and 91/442
  cross-class edges. All 31 live progression routes, `just test`, ownership,
  graph, formatting and clippy gates pass. The next audited boundary is the
  twelve-callee live `World.loadLocation` chain.
- Audited `World.loadLocation` and found a real omitted cross-owner reset
  (2026-08-09). Java's `resetLocationRuntimeState` clears
  `GameState.mapAvailable` and all five quest-item slots; Rust reset only the
  World-owned enemy tables, so map/quest state could survive a location change.
  The sole GameState owner is now passed through the production load and reset
  in place. The `level-load` oracle seeds and observes those foreign fields for
  three sequential real locations, growing from 179 to 185 exact observations;
  its candidate adapter now also drains the same synchronous empty-section
  award/HUD effects as the live Session. A location-2 archive smoke and the
  actual map-travel route guard the reset in direct and player-visible paths.
  `level-load.toml` covers fourteen observable direct calls and documents
  `System.gc` as the sole VM-only hint rather than inventing a Rust no-op. The
  graph is 15 manifests/199 entries covering 153/734 unique reviewed internal
  and 96/442 cross-class edges; 31 N70 scenarios now compare 14,664 fields with
  zero differences or omissions. Full tests and lints pass. The next load audit
  is the ordered eight-call `World.loadSublevelRuntime` stage chain.
- Made the game-owned main-menu Exit route terminate the native host
  (2026-08-09). Previously the exact translated confirmation, `destroyApp`,
  settings save, and double `notifyDestroyed` behavior ran, but Bevy consumed
  none of it and kept rendering forever. A post-input host system now turns the
  notification into one successful `AppExit` without re-running `destroyApp`.
  The `screen-router` oracle is exact across 2,021 observations and now locks
  the eight-row sweep's one platform request/three total notifications. A live
  fresh-install test crosses raw desktop input, both menu screens, RMS, and the
  event loop; three lifecycle edges bring the graph to ten manifests/101
  edges.
- Connected installed MIDlet properties and the “play more games” route to the
  desktop (2026-08-09). `JarResourceSource` now overlays a same-stem JAD on the
  JAR manifest, including continuation parsing and descriptor precedence, so
  N70 recovers its JAD-only `SiteURL`. A post-input/pre-shutdown host system
  sends the exact argument to an injectable `platformRequest` backend;
  production uses `xdg-open` without a shell. The real fresh-install/menu test
  records `http://wap.igraem.net`, requires it before `AppExit`, and preserves
  N70's fallthrough into `resumeGameplay`. The Java harness receives the same
  descriptor property, `screen-router` stays exact at 2,021 observations, and
  two lifecycle edges bring the graph to ten manifests/103 edges.
- Made the broad native test command reliable: its two real-GPU presentation
  probes now serialize device creation. Concurrent Mesa/Vulkan initialization
  could previously SIGSEGV the `present_roundtrip` process, so Cargo aborted
  before starting the later `progression` acceptance binary. A normal parallel
  `cargo test -p stalker-linux` now runs 136 library tests plus all corpus,
  presentation, 27 progression, and replay integrations successfully.

## Important findings

- There is one game with many ports, not many distinct games.
- Four implementation lineages are present; see `VARIANTS.md`.
- The M3G builds contain 35 classes, three `*.m3g` scene/model files, 63 custom
  `*.z1` object files, PNG textures/UI, MIDI/AMR audio, and opaque level data.
- E60 is 352x416 portrait with half-resolution world textures; E61 is 320x240
  landscape with higher-resolution world textures and separate character skins.
- N70 is the largest M3G package and contains the richest high-resolution asset
  set. English Nokia 6630 is the best semantic reference because its bytecode
  lineage closely matches the Russian/Czech M3G versions and its user-facing
  strings are readable.
- The non-M3G variants appear to carry a custom low-resource renderer adapted
  into several device-specific codebases, except for the 42-class Sony Ericsson
  branch, which uses Mascot Capsule Micro3D v3.
- The opaque resource `d` changes between language variants and is a priority
  target for decoding.
- Built `_reference/resources.sqlite3`: 46 build payloads, 41 JADs, 4,303
  resource occurrences, and 616 unique blobs (about 3.0 MB of deduplicated raw
  resource data).
- Implemented Rust structural parsers for `*.z1`, `objects`, `l0`-`l16`, `g2d`,
  `d`, and the standard M3G container/object framing plus its scene and
  animation subset.
- Validated those parsers against every matching unique catalog blob: 63 Z1
  meshes, two object tables, 34 level files, 10 G2D packs, and 37 data packs.
- Validated all three unique M3G files across their 60 build occurrences,
  including section lengths, zlib streams, Adler-32 checksums, object framing,
  header metadata, and external references. `Lights.m3g`, `ForestDecors.m3g`,
  and `pers.m3g` contain 24, 60, and 200 objects respectively.
- The M3G files are version 1.0 output from `H3T Export Plugin Ver.1.2`. The
  typed decoder resolves their object references and the mesh/light path:
  transforms, appearances, materials, external textures, vertex arrays and
  buffers, triangle strips, meshes, worlds, animation controllers/tracks/
  keyframes, typed light attenuation/color/mode/intensity/spot fields, and
  relevant render state. Unknown object types remain preserved.
- Reconstructed the G2D payload as seven valid standalone PNG streams.
- Identified the L6 `d` variant as a one-font pack; other parsed builds store two
  fonts before the shared text/sprite tables.
- Added a provisional high-confidence class map in `CLASS_MAP.md`.
- Recovered the compact Latin glyph code page, including its deliberate `o`/`0`
  and `s`/`5` glyph reuse, and decoded all 395 English string-table entries.
- Added a Rust extractor for packed PNGs, font metrics, and localized string
  tables.
- Added `stalker-scene`, a renderer-neutral serializable scene model. Its Z1
  converter follows the recovered Java loader semantics and converts all 63
  unique meshes in the corpus. Its M3G converter renders the 7-mesh
  `ForestDecors` and 20-mesh `pers` graphs and converts meshless `Lights.m3g`
  to a ten-light SceneV1. `pers` evaluates 32 mesh-node tracks and its embedded
  light translation over 2,800 ms; `Lights` evaluates orientation, RGB, and
  intensity tracks over 1,000 ms.
- Added `stalker-site-export`, which reads the catalog read-only and emits a
  versioned content-addressed static dataset. The `full` profile includes source
  blobs and derived media; `safe` emits metadata and provenance only.
- Full exports update media directories in place so a running Astro development
  server does not lose its static-file watch. Viewer asset loads also retry
  transient 404s and report the resolved URL; safe exports still remove all
  blob and derivative media explicitly.
- The full exporter reconstructs G2D images and bitmap-font atlases, converts
  BMP to PNG, normalizes Z1 to SceneV1 JSON, and produces Ogg Opus plus MP3
  browser previews for all five AMR, 21 MIDI, and three MMF resources.
- Added a static Astro museum with faceted archive search, 46 build pages, 616
  resource pages, provenance, image controls, playable audio, and exhibits. The
  production build generates 1,268 pages.
- Grouped all 34 recovered `l0`-`l16` variants under a visible **Built maps**
  museum section with SVG previews. Museum Back navigation stores the resource
  card and viewport offset rather than a fragile document pixel coordinate, so
  it returns to the same place even after a long index traversal.
- Split the website presentation into a restrained, Wikipedia-like light
  encyclopedia and a separate dark museum mode. Archive images are static and
  non-museum pages avoid decorative motion; artifact-driven texture, animation,
  3D camera, and audio controls remain in the museum. Resource catalogs,
  indexes, build listings, and exhibit navigation sort first by media type and
  then by canonical filename, with stable filename/hash tie-breakers.
- Centered museum PNGs and made their initial pixel zoom adaptive: small assets
  open at the largest fitting power-of-two scale up to 1600%, while images that
  are already large remain at 100%. Reset returns to that useful fitted scale.
- Replaced the museum's stencil gap-fill/culling workaround with a real
  two-sided single pass backed by `Depth32Float`. Both orientations participate
  in the same depth test, so the closest surface wins without hiding half the
  model or exposing a distant second-pass face. Two-sided inspection is the
  museum default; the toolbar can restore faithful recovered culling. SceneV1
  and native reference snapshots retain source culling semantics.
- Fixed the `Room1_00.z1` translucent black stripes at their actual boundary:
  WebGL may sample encoded alpha 255 infinitesimally below 1.0, so alpha cutoff
  comparison now allows half one 8-bit UNORM step. Encoded 254 still fails a
  255 threshold. Sky1, Room1, open Z1 shells, and front/rear MBAC characters
  remain permanent browser canaries.
- Added `stalker-web`, a Rust/WASM wgpu Z1/M3G viewer with WebGPU/WebGL2 support,
  high-DPI rendering, orbit/pan/zoom, pointer-lock fly controls, and M3G
  animation play/pause/scrubbing.
- High-DPI canvas backing sizes are clamped, with aspect ratio preserved, to
  `max_texture_dimension_2d`. This fixes wgpu surface configuration failures on
  WebGL adapters capped at 2048 pixels (including the reported 2220×1290 case).
- Tightened the interactive camera's near/far range relative to scene bounds
  and moved inspection depth to `Depth32Float`. Standalone/assembled Mascot
  views use the runtime's Z-up basis plus a normalized 180-degree Z presentation
  rotation; M3G/Z1 remain Y-up. Full native snapshots were regenerated.
- Corrected Mascot's 4,096-unit fixed-point boundary for vertices, bind/action
  affine translations, and MTRA translations. Previously standalone framing
  concealed the scale error while room placement offsets became negligible,
  making every assembled object appear piled at one coordinate. Corpus tests
  now require distinct source placements to remain distinct after assembly.
- Recovered `Fire1_00.mbac`'s missing five-pattern animation from the Java
  `200 ms` pattern-selection loop. Pattern zero is empty in those models, so
  treating it as the default had made both Fire resources completely invisible.
- Made native encyclopedia previews use the museum's explicit two-sided preview
  contract while leaving faithful `SnapshotOptions::default()` unchanged. This
  restores the visible textured slabs for `Lamp3_00.mbac` and
  `IndustryBuildB1_00.mbac`; checked browser images now cover both plus Fire.
- Connected byte-distinct model resources into explicit version families, then
  extended the identity across the Z1 and MBAC formats (2026-08-20). Matching
  logical level, section, record kind, and record ordinal proves 61 placed
  cross-format pairs without relying on filenames; that evidence establishes
  the packaging stem convention used to pair the two shipped-but-unplaced
  models as well. The resulting 63 level-object families each contain one Z1
  payload and both Mascot texture tiers. They share one museum shelf card and a
  model-version dropdown labelled by renderer lineage. Unpaired Mascot-only
  characters and effects remain separate. Texture-set selection remains a
  separate dropdown, and orbit/fly transforms survive switching because camera
  storage is keyed by the family rather than the individual hash. The paired
  standalone presentations now share coordinates as well as identity: Z1's
  `(x, y, z)` becomes Mascot's `(x, -z, y) * 100 / 4096`, matching both the
  UAZ bounds and its apparent browser size instead of leaving the MBAC version
  40.96 times smaller under the preserved Z1 camera.
- Added a museum-wide game-build lens with an explicit complete-dump mode and
  all 46 archives. The selected build filters the museum index, persists in
  links, scopes ordinary exhibit previous/next navigation, and resolves a
  same-name resource family to the exact hash and texture set in that build.
  Firefox verification selected `sony-ericsson-k500_en.jar`, routed the K750 UAZ page
  to the K500-family hash, showed 121 build artifacts, and preserved the camera.
- Added same-build Z1 texture resolution and device-variant selection. All 63
  models resolve without missing material textures into 127 texture sets; the
  renderer implements texture sampling, alpha thresholds, alpha/additive blend
  modes, and the mesh-wide culling behavior recovered from Java.
- Audited every corpus Z1 render constant against the Java loader and official
  JSR-184 values. This corrected an inverted flag: value `1` means `CULL_NONE`,
  not back-face culling, for `Barrel1`, `Barrel2`, and `ConcreteTube1`. It also
  restored the loader's nearest texture filtering and made both renderers apply
  the associated two-sided lighting by flipping back-face normals.
- Extended that audit to material and compositing state. SceneV1 now preserves
  diffuse/emissive color, unlit material selection, and M3G vertex color when
  the specification says it is active. The Z1 loader's default `0.8` diffuse
  material and white-emissive rule for `Sky1_00`, `Sky2_00`, and `Sky3_00` now
  drive both native and WASM output. M3G appearances use their decoded white or
  gray diffuse colors instead of an invented viewer palette.
- Corpus regressions lock the complete observed M3G state rather than broad
  constant ranges: back culling, smooth shading, CCW winding, depth test/write,
  RGB-only writes, `REPLACE`/`ALPHA` blending, zero alpha threshold/offset,
  texture `MODULATE`, repeat wrapping, base-level nearest filtering, and no
  vertex-color tracking. Every Z1 mesh also has one uniform culling flag across
  all its materials, validating the current scene-wide culling representation.
- Decoded all 37 M3G animation controllers, tracks, and keyframe sequences.
  `pers` contains 16 linear mesh-translation and 16 general-path SLERP
  mesh-orientation tracks plus one light track; `Lights` has four light-property
  tracks. No M3G contains `SkinnedMesh`, so `pers` requires node animation but
  not skeletal skinning. Native and WASM renderers evaluate the mesh tracks,
  and exact native 0/700 ms pose digests guard the result.
- Implemented bounded Rust parsers for Mascot Capsule Micro3D version-5 MBAC
  models, MTRA action tables, and indexed BMP atlases. Corpus validation covers
  all 164 unique models, all three unique action tables, and all six unique
  `t1`/`t2`/`t3` atlases. The models total 9,990 vertices/normals and 8,820
  textured polygons; observed bone counts are one/12 and pattern counts are
  one/six.
- Added Mascot-to-SceneV1 conversion with bind hierarchies, per-vertex bone
  ownership, all recovered action transform types, linear keyframe evaluation,
  dynamic pattern masks, quad winding, pixel-space atlas UV normalization,
  nearest filtering, palette-zero transparency, per-polygon culling, and exact
  half/add/reverse-subtract blend equations. The native renderer proves that a
  12-bone character changes pose between frame 0 and frame 90.
- Corrected the format-wide MBAC front-face convention. Mascot's recovered
  projection uses +Z (`w = z`) while SceneV1 uses a right-handed -Z camera, so
  copied polygon order exposed back-of-head and rear-building surfaces. MBAC
  normalization now reverses each triangle; a structural test checks all 164
  models against their decoded outward normals, and both `pers_killer` model
  lineages are permanent front/rear browser canaries.
- Recovered build-aware Mascot resource binding. Environment models use the
  shared `objects` registry; Java call sites bind `pers_*` to `t3` plus
  `anim_pers`, `weap_*` to `t2` plus `anim_weap`, and `flash` to `t3` plus its
  own action. `Sky3_00` is the only surviving unregistered model; a former
  sibling-based `t3` inference was disproven because its UVs select that
  atlas's fire/foliage cells, while no Sony Ericsson archive carries
  `texsky3.png`. Its standalone museum geometry is now intentionally
  untextured instead of displaying unrelated sprites.
- Exercised a production WASM build in headless Firefox through the WebGL
  fallback with multiple texture-set selections and validated the emitted WASM.
- Added `stalker-render`, a deterministic fixed-camera CPU rasterizer mirroring
  the current museum scene/material semantics. Corpus tests rasterize all 63 Z1
  meshes with same-build textures.
- Added five provenance-locked 320×240 reference snapshots: three texture sets
  for identical `IndustryBuild2` geometry, additive-alpha acid, and the barrel's
  Java-verified `CULL_NONE` behavior. Regeneration verifies both raw-pixel
  digests and PNG SHA-256.
- The full site exporter now emits 297 native fallback snapshots: 127 for Z1
  texture sets, 164 for Mascot, and three each for `ForestDecors.m3g` and
  `pers.m3g`. The museum shows one while WASM loads. The safe profile was
  verified to contain no blobs, derived snapshots, or texture URLs.
- Full and safe website catalogs expose M3G and Mascot structure. The full
  profile exports all 164 MBAC files as normalized SceneV1 with exact PNG atlas
  derivatives; 16 character/weapon/flash model variants include playable MTRA
  animation. The Rust/WASM viewer performs bone deformation and pattern
  visibility updates per frame with play/pause/scrubbing. MTRA stores abstract
  frames, so the current 30 fps museum preview rate is explicit and awaits
  reference-runtime timing calibration.
- Implemented a bounded Rust SMAF/MMF parser for the three unique corpus files.
  It validates the file-wide complemented `0x1021` CRC, parses/preserves CNTI,
  MTR/Mtsu/Mtsq framing and the `1d0f` carrier trailer, and decodes all 920
  Handy Phone events: 465 notes across six tracks plus 18 Yamaha setup SysEx
  messages. Corpus tests reject every truncation before the declared checksum.
- Added a deterministic, explicitly approximate SMAF-to-Standard-MIDI
  conversion and `stalker-extract smaf-midi`. It preserves millisecond timing,
  note/controller events, octave shifts, percussion state, and setup SysEx but
  clearly states that Yamaha MA synthesis and custom voices are not emulated.
  TiMidity accepts all three transcriptions; the largest reports zero cut/lost
  notes. Full exports now include downloadable MIDI plus playable Ogg/MP3,
  structured per-track analysis, metadata tags, and the warning in both archive
  and museum pages.
- Website catalogs expose M3G version, authoring tool, external
  dependencies, section compression, and object-type counts. The full profile
  marks the two mesh-bearing files rendered and exposes SceneV1, snapshots, and
  interactive WASM views. Meshless `Lights.m3g` now exports its typed SceneV1
  for room composition but remains a partial standalone exhibit. Current totals
  are 599 rendered/playable, one partial, and 16 metadata-only resources.
- Recovered the shared level semantics from matching M3G and Mascot consumers.
  The 34 unique maps total 182 sections, 338 viewpoints, 186 transition paths,
  1,428 scenery instances, 310 lights, 1,034 oriented props, 128 interactive
  records, and 432 enemies. LevelMapV1 applies the runtime coordinate system,
  validates initial/destination viewpoints, preserves uncertain controls, and
  embeds the matching 99-entry M3G or 89-entry Mascot object registry. Every
  placed object index resolves in range.
- Added static SVG map figures to encyclopedia pages and a minimal interactive
  museum map with pan, zoom, route/object/enemy layers, and named object hover
  labels. Exported level records now carry 136 exact build-aware model/texture
  relationship sets and direct resource hashes. A fresh safe-profile audit
  produced exactly 617 JSON files, no blob/derived directories or asset URLs,
  while retaining aggregate map analysis and provenance relationships.
- Added a renderer-neutral placement graph for 3D room assembly. It resolves
  every placed record through its same-build registry and reproduces the two
  proven Java conventions instead of sharing a guessed Euler order: M3G uses
  X/Z/Y pre-rotation, while Mascot uses X/-Y/Z plus its axis conversion and
  `0.0245` world-to-model scale. All 34 corpus maps pass finite-transform and
  no-record-loss checks; skipped Mascot lights and placeholders stay explicit.
- Exported 136 exact build-bound placement-v5 manifests, one per level resource
  variant. Every instance points to the matching SceneV1 model and texture hash
  rather than a filename guess; v5 includes the v4 registry/render metadata, Java
  parallel-array indices, Sprite3D timing, section ambient/background data,
  exact M3G source-node selections, per-material textures, enemy spawns, and
  composed special-character components. It additionally preserves all 338
  viewpoints with raw positions/yaw limits and exact M3G/Mascot-basis camera
  poses, plus validated viewpoint and explicit section-link destinations for
  every build-expanded room.
  The safe profile was re-audited at 617 metadata JSON files with zero placement
  files, blob/derived directories, or placement/model/texture asset URLs.
- Extended every full-profile level room with the recovered M3G Sprite3D path.
  The 136 manifests contain 726 build-expanded sprites: static sprites and 60
  fire-sheet instances render as camera-facing unit quads with exact textures,
  Java record scale, eight-column/five-frame crop, 200 ms cadence, and
  per-instance phase. All referenced sprite/model/texture assets exist.
- Added typed runtime lights to SceneV1 and the WASM room shader. All 728
  build-expanded sections retain header ambient/background data; 930 M3G light
  placements resolve `Lights.m3g` user IDs 1-10 and evaluate ambient,
  directional, omni, and spot color/intensity/attenuation/cone state per frame.
  The 310 Mascot light records remain explicitly skipped because that Java
  loader skips them. Specular material response and native reference-renderer
  lighting remain pending.
- Recovered both level character loaders. The 136 manifests expand the 432
  source enemies to 1,728 exact-build spawn records and contain 232 type-4
  special-character placements. M3G rooms select body IDs 1-12 and accessory
  IDs 22-24 from `pers.m3g`, restrict the bandit/killer/stalker/soldier skin to
  the body, and retain embedded `texobj2` materials. Mascot rooms compose the
  matching `pers_*` body with its optional AK74/Groza/L85 model and exact
  `t3.bmp`/`t2.bmp` atlases. All spawns are deliberately shown as an archival
  overlay; viewpoint/direction flags stay serialized for future gameplay-state
  visibility rather than being guessed.
- Exact-build level manifests now assemble all sections into one partitioned
  Rust/WASM scene instead of uploading one room per page load. The room selector
  and recovered viewpoint/section links switch resident primitive and light
  ranges in-canvas, apply section bounds/backgrounds, retain culling and
  animation state, and update the URL through history without reloading. The
  existing parent/local transform and live M3G/Mascot animation paths remain
  shared. A Firefox/WebGL2 regression loads the two-section `l0` canary and
  proves that both room controls, the same Viewer identity, build selection,
  URL state, and inspection settings survive a switch. Portal routes now remain
  distinct when several lead to the same room and place the camera at the v5
  destination viewpoint with the signed Java initial yaw; direct
  `?section=&viewpoint=` URLs reproduce the same pose. Corpus tests prove every
  viewpoint pose is finite and faces its section anchor in both runtime bases.
  Collision and combat-driven character visibility remain follow-up work.
- Level manifests now expose the recovered initial section/viewpoint. Museum
  levels start there in Fly mode, retain the same camera when the exact object
  build changes, and use pointer lock for unbounded mouse look. Trusted-browser
  regressions require LMB forward, RMB backward, rightward mouse motion turning
  right, Escape returning to Orbit, and the deliberately finer 0.4-radii/s
  mouse speed versus 1.5-radii/s W/S speed.
- Added canonical `just` workflows. `just site-build` completes the full
  exporter/WASM/static-site pipeline; the safe build keeps raw resources out of
  publication output.
- Added an original-bytecode symbol catalog covering all 46 builds: 1,578 class
  occurrences, 24,700 fields, and 18,198 methods. It records exact and normalized
  hashes, descriptors, constants, API calls, field references, and resource
  strings without treating CFR output as identity.
- Generated 1,429 same-lineage and 341 cross-lineage class match candidates.
  Same-lineage matching has 1,424 mutual-best results; every candidate remains
  unreviewed until behavioral evidence promotes it to the manual symbol map.
- Expanded the hash-validated reviewed map to 34 semantic classes/188 class
  occurrences, 727 semantic fields/3,243 field occurrences, and 439 semantic
  methods/2,084 method occurrences. Reviewed behavior now covers lifecycle and
  screen routing, Canvas input/visibility, persistence, sprite tables, core
  health/carry state, item rules, the gameplay update entry point, and complete
  N70 audio settings/playback/vibration state. The canonical N70 baseline is
  now complete at 667/667 fields and 402/402 executable methods.
- Chose Russian Nokia N70 as the quality-based canonical Java preservation
  baseline and retained English Nokia 6630 as the semantic naming reference.
  `java/reconstruction/builds.toml` now accounts for all 46 payload occurrences with
  exact hashes, four lineage roots, language/device policy, and source-layer
  composition. Validation finds 44 exact and 44 normalized class-tree variants:
  only the intentional Russian E1000/V3x aliases and the English/Russian LG
  C1100 class trees coincide.
- Promoted all eight representative CFR trees into
  `_reference/java-reconstruction/snapshots/`: 264 tracked Java files with exact source,
  class-file, shape, build, lineage, and decompiler identities. A checked index
  prevents incomplete representative coverage, and semantic overlays connect
  all 188 accepted class occurrences without editing the snapshot sources. The
  N70 overlay explicitly distinguishes name-only recovery from complete-class
  evidence and now marks the fully recovered `GameState` accordingly.
- Added the complete canonical named N70 reconstruction under
  `java/reconstruction/mappings/m3g-n70/`: 35 semantically named original classes
  totaling more than 11,000 lines, plus the reviewed `ItemType` enum. A Tiny-v2
  map performs type-safe decompiler renaming, and a validator enforces exact
  class coverage, original-name provenance, accepted member mappings, and the
  absence of wholly undecompiled methods or inferred-type placeholders. The
  full 36-file tree compiles against declaration-only Java ME/JSR-184 stubs.
  All JADX warning sites were reconciled against CFR/bytecode, including broken
  monitor blocks, item-carousel termination conditions, the level-transition
  scan, and quest-chain case 12. The full `GameState` now carries the
  reviewed enum-based weight/price rules and typed armor properties instead of
  magic switches and anonymous short-array slots. All original N70 members now
  have reviewed semantic names.
- Applied 1,069 accepted member mappings directly to the canonical N70 source.
  `Application`, `GameCanvas`, the full `Screen` interface and every
  implementation/call site, `GameState`'s reviewed entry points, and
  every `ResourceManager` field/method now uses semantic names.
  The complete mapping is descriptor-validated against original bytecode.
- Added an exact per-class semantic coverage report. The N70 baseline contains
  667 fields and 402 non-constructor methods; all 667 fields and all 402 methods now
  have reviewed semantic mappings. This makes the remaining naming work a
  completed bytecode-backed checklist rather than an informal readability
  claim.
- Completed the corpus-wide GameState audit across all 20 M3G and nine Mascot
  builds. It identified explicit M3G/Mascot combat balance, three M3G input
  families, device camera/UI/map policies, and a Czech N70-only swap of item
  113/114 weights. Custom-general/custom-low `g` classes are unrelated. These
  differences will become typed policies in the combined archive source tree,
  not conditionals hidden in a flattened decompiler merge.
- Added a machine-validated GameState delta ledger covering all 29 rich builds,
  50 method ordinals, and 79 normalized shapes. Thirty-three methods are
  exact-common; 17 varying methods resolve to 46 explicit policy shapes. Each
  shape and its archive-membership digest are locked to original bytecode.
- Added four focused immutable CFR class sources for Czech N70, Czech E60,
  Samsung Z140V, and Nokia 6111. Their manifests lock source/class/method hashes;
  together with the eight full representatives they cover all 79 rich
  GameState shapes, including the six shapes absent from the main snapshots.
- Extracted the exact-common dialogue database into generated typed Java:
  18 speakers and 44 phase graphs. The preservation gate now compares every
  choice-layout and text-ID array against all 29 original rich-build classes,
  alongside armor tables and manifest-selected balance profiles.
- Added the M3G World method ledger: all 20 builds and 89 ordinals are covered;
  79 methods are exact-common and ten device-policy methods account for 30
  shapes. All nine Mascot World classes are bytecode-shape identical within
  their separate renderer lineage.
- Added the minimal three focused M3G World sources (Czech E50, Samsung Z140V,
  Czech Nokia 6111). Seven focused classes plus the complete snapshots now
  provide verbatim decompiler evidence for all 188 GameState and M3G-World
  method shapes across two independently validated coverage groups.
- Completed rich-lineage `ResourceManager` ledgers. Across 20 M3G builds, 17
  raw signatures are exact-common, seven universal signatures vary, and two
  methods are device-optional: all 496 occurrences and 40 signature/body shapes
  are locked to archive membership. All nine Mascot builds have 24 exact-common
  signatures plus four `readSpriteTables` bodies, for 225 occurrences and 28
  shapes. The ledger names helper bodies individually because optional M3G
  methods shift the semantic role of later obfuscated letters.
- Added six focused ResourceManager CFR sources for M3G Nokia 6111/7370/E60 and
  Mascot K500/S700/K750. Thirteen focused sources plus the full snapshots now
  prove all 256 GameState, M3G World, and ResourceManager method/signature
  shapes across four validation groups.
- Completed rich-lineage `LoadingScreen` ledgers. M3G has six exact-common
  ordinals and four varying ordinals, totaling 19 shapes across all 20 builds;
  all nine Mascot builds share one exact nine-shape class. The variants retain
  E60 geometry, Nokia 6111 audio initialization, standard synchronous loading,
  and localized 6630/Samsung 375x375 memory-probe behavior.
- Added focused E60, Nokia 6111, and Samsung LoadingScreen CFR sources. The full
  evidence gate now covers 16 focused sources, six groups, and 284 method or
  signature/body shapes.
- Completed all-lineage `Application`/`Main` ledgers. M3G has 12 methods in
  every build but 14 raw signatures/21 signature-body shapes; Mascot is exact
  at 11 methods/shapes. Custom-general varies between 13, 14, and 15 methods
  (17 signatures/29 shapes), while custom-low has 13 or 14 methods (14
  signatures/16 shapes). Nine focused sources plus the snapshots cover all 77
  Application shapes. The audit separates Screen descriptor drift from real
  image-eviction, construction, command-listener, site-request, garbage-
  collection, and worker synchronization policy. It preserves the 12-build
  custom-general unsynchronized-notify defect rather than repairing history.
- The full focused-source gate now covers 25 sources, ten groups, and 361
  method/signature-body shapes.
- Completed all-lineage `GameCanvas` ledgers. M3G has 18 shapes across a fixed
  nine-method class and Mascot is exact at nine; custom-general has 11
  signatures/24 shapes including M600 pointer callbacks, while custom-low has
  nine signatures/14 shapes. The audit preserves E61 landscape keys, Samsung
  all-key release and 20 ms render throttling, the 6630/Samsung startup-failure
  repaint loop, six software-renderer key families, font policy, and the
  synchronized versus defective unsynchronized `notifyAll` behavior.
- Added seven focused GameCanvas sources for Samsung Z140V, E398, M600, LG
  M4410, Nokia 6600, LG U8120, and SGX620. The complete focused-source gate now
  covers 32 sources, 14 groups, and 426 method/signature-body shapes.
- Completed semantic recovery of N70 `ItemTransferScreen` and `TradeScreen`.
  Both now name their inventory controller, active panel, initialization and
  rendering, carousel switching, input routing, and activation behavior. All
  four true M3G/Mascot counterparts are linked while their device-specific
  layout remains explicit build policy.
- Completed the bytecode-backed N70 `World`: all 145 fields and 87 executable
  methods now name locations and sublevel connections, radiation and
  enemy state, clocks/recoil, world-mode transitions, the frame dispatcher,
  and camera-input directions. E61 is now linked as the fourth true World
  occurrence. M3G camera ownership, Mascot renderer ownership and short-width
  radiation storage, and all four platform-specific transition shapes remain
  separate rather than being normalized into false equivalence. Lifecycle
  recovery now includes reset, level parse/normalization, object registry,
  sublevel construction/release, clocks, radiation, timed/ending modes, draw,
  and unload with renderer/device policy locked by per-build hashes.
  Serialized level sections/counts, derived viewpoint navigation, camera/aim
  bounds, object-registry columns, and runtime object caches are now named too.
  Type-4 registry values are preserved as a character attachment node and
  initial animation time. Typed `ObjectRegistryType` and `RuntimeObjectRole`
  enums now replace internal loader magic numbers without removing its original
  byte boundary, while M3G-only light data remains an explicit adapter
  boundary for the eventual shared `LevelData` model.
- Completed N70 `CharacterModelFactory` (4/4 fields, 6/6 methods) and
  `Z1MeshLoader` (15/15 fields, 8/8 methods). Character variants now expose
  weapon type, raw body/weapon variant, node attachment, textures, and special
  interactive construction. Z1 loading names geometry/normal/UV buffers,
  per-material indices, the texture-pass cache, and sprite sentinels. K300's
  split character factory and separate MBAC/MTRA resource factory remain
  renderer adapters rather than false occurrences of M3G-only helpers.
- Completed N70 `InformationScreen` (5/5 fields, 6/6 methods) and the
  byte-identical four-build `ScrollableTextScreen` (21/21 fields, 11/11
  methods). The latter now exposes semantic bounds, attribute-row, wrapping,
  clipping, localized-text, and auto-scroll APIs to every canonical caller.
- Completed N70 `ItemCarousel`: all 15 fields and ten methods name its geometry,
  scroll and cursor state, paired carousel, counts, equipment slots, item-sprite
  lookup, drawing, input, and activation. All four counterparts are linked;
  E61/K300's extra vertical offset and Mascot's missing equipment overlay are
  preserved as layout/render policy.
- Completed semantic recovery of N70 `AudioManager`: six fields and four
  methods now name persisted settings, runtime enable flags, MMAPI players,
  active-player state, initialization, playback, vibration, and stop/rewind.
  The reviewed map retains Nokia 6630, N70, E61, and K300 differences in track
  count, codec, volume, secondary MIDI caching, and vibration timing.
- Completed semantic recovery of N70 `IntervalTimer`: all seven fields and both
  methods now describe deadline, repeat, completion, and expiration-count
  behavior. All eight representative occurrences are linked, and the explicit
  cancellation API present only in custom-general/low builds is archived as a
  lineage extension rather than folded into the N70 baseline.
- Completed semantic recovery of N70 `InputState`: all 26 fields and both
  behavioral methods now name raw keys, digit alternatives, soft keys,
  direction timestamps, and acceleration-threshold state. The archive records
  that M3G releases one key and resets its timestamp, while Mascot clears all
  mapped key booleans on any release and retains timestamps; software-renderer
  lineages have no standalone counterpart.
- Strengthened snapshot validation so `complete-class` is a checked invariant:
  every original field and every non-constructor method must have an accepted
  mapping. A regression test proves an incomplete class cannot claim that
  status merely by linking a reviewed source file.
- Promoted N70 `GameCanvas` to structurally complete (all five fields and seven
  methods) and applied the same exhaustive-member invariant to the already
  complete four-method `Screen` contract.
- Completed N70 `Application`: all 17 fields and 11 non-constructor methods now
  name the screen graph, selected player profile, guarded and forced screen
  transitions, gameplay resume, player-name storage, and MIDlet lifecycle.
  All eight representative Applications are linked; reduced V3x/LGC screen
  ownership and lifecycle/image/input/thread differences remain explicit
  lineage policy instead of being forced into the N70 source.
- Added executable canonical Java behavior tests for raw-key mapping, release
  timestamps, retained hold state, one-shot timer sentinels, repeating counts,
  reset behavior, lookup-table angles, Euclidean distance, numeric helpers, and
  sentinel-array removal; they run inside `just java-named-check`.
- Completed N70 `PlatformUtil`: all seven fields and 17 methods now name its
  sine lookup tables, arccosine interpolation, RNG, FPS window, resource
  streams, stripped-PNG reconstruction, numeric helpers, and compact-array
  removal. N70/6630/E61/K300 occurrences are linked, with K300's absent packed
  stream close helper retained as an API difference.
- Completed structural semantic recovery of N70 `ResourceManager`: all 14
  fields and 23 executable methods now describe RMS persistence, image
  residency, the `/d` sprite-table schema, recursive composites, and bounds.
  The eight representative occurrences retain their distinct save schemas and
  device/lineage image policies.
- Completed N70 `LoadingScreen`: all 11 fields and eight methods now describe
  activation routes, synchronous actions, bootstrap ownership, and the startup
  deadline. All eight representative counterparts are linked while preserving
  asynchronous V3x/L6/LG workers and the English 6630 memory probe as explicit
  platform variants.
- Completed the N70 `EmptySceneScreen` and `ConfirmationDialog` Screen
  implementations. Their four methods are linked across every genuine
  M3G/Mascot or all-lineage counterpart, including device-specific modal
  geometry and differing confirm key codes.
- Completed N70 `PlayerNameScreen`: all four fields and three methods now name
  its eight-byte buffer, length, selected glyph, row stride, rendering, and
  profile flow. All builds are linked while five/six-column keyboards and
  three/six-profile policies remain explicit.
- Completed N70 `FramedScreen`: all 18 fields and five methods now name the
  role-major prompt table, paired routes, content rectangle, dirty redraw clip,
  and polymorphic hooks. Eight-build evidence preserves literal M3G/Mascot
  bounds, resource-derived software bounds, recalculation timing, and platform
  chrome as separate layout policies.
- Completed N70 `ListMenuScreen`: all 25 fields and seven executable methods
  now name its activation tables, selection and scrolling state, wrapped
  journal layout, virtual row renderer, cursor animation, redraw modes, and key
  routing. All eight builds are linked. Software repaint-worker/context-4
  behavior, fixed-table differences, device cursor sprites, and lineage-specific
  visible-span boundaries remain archived rather than normalized.
- Completed N70 `SettingsScreen` and `SaveSlotScreen`: both one-field menu
  specializations now have every executable method named and all eight builds
  linked. The archive preserves two versus one audio settings, three versus six
  profile slots, encoded glyph-name storage, different selection keys, and the
  software lineages' distinct deletion persistence, timing, routing, and
  selected-index repair.
- Completed N70 `MainMenuScreen`: all 15 fields and 11 executable methods now
  name the profile-aware carousel, routes, selection bounds, animation state,
  label coordinates, rendering, timing, and activation actions. All eight
  counterparts are linked while immediate 6630 transitions, E61 background
  helpers, and software repaint workers remain explicit. Original bytecode
  corrected JADX's nonterminating deadline expression plus incorrect context 10
  and 15 switch exits in the canonical source.
- Extended reviewed-member provenance to exact per-build method occurrences and
  explicitly marked singleton variants. Main-menu E61/6630 descriptor/name
  drift, build-only background helpers, and 6630's deferred-site flag are now
  first-class mappings rather than omissions or false shared signatures.
- Completed the N70 `GameplayScreen` facade: its one write-only artifact field
  and six executable methods now name guarded GameState/World/Hud frame work and
  gameplay teardown. The software counterparts are correctly classified as a
  separate gallery-shooter engine, not platform wrappers; all 40/41 fields and
  26 methods are mapped. Their 11-short target record now has documented
  geometry, side-mask, health, sprite, timer, lifecycle, and weapon columns;
  named body reconstruction still must preserve bytecode monitor semantics and
  neutral hazard/special-weapon A/B identities.
- Completed N70 `Hud`: all 57 fields and 28 executable methods now name the
  weapon/muzzle-flash, reticle/target, health/radiation/damage, dialogue,
  world-map travel, loading/death/continuation, opening-narrative, and money
  notification state. Only 6630, E61, and K300 have standalone counterparts;
  their map lifecycle, frame source, coordinates, sprite IDs, dialogue layout
  and scrolling, and platform initialization remain explicit profile/policy
  differences. Regression tests lock the four original member shapes and the
  exact dialogue speaker-ID table.
- Completed N70 `EquipmentScreen`: all three fields and five executable methods
  now name its shared inventory controller, item carousel, description panel,
  item-description text lookup, rendering, equip/unequip input, and activation
  layout. All four genuine M3G/Mascot counterparts are linked while their
  portrait, landscape, and K300 chrome/text geometry remains build policy.
- Completed N70 `CharacterScreen`: its selected attribute row and six
  executable methods now name rendering, upgrade input, activation, the
  allocation summary, and the five-value derived-stat projection. Four real
  M3G/Mascot counterparts retain their composite, coordinate, and localized
  glyph differences as explicit layout/content policy.
- Completed N70 `GameState`: all 184 fields and 48 executable methods now have
  reviewed semantic mappings. Exact per-build ledgers preserve camera,
  audio/haptics, K300 refresh, optional debug-overlay, dialogue, and balance
  differences; the bytecode-repaired Hose phase-2 branch remains locked.
- Completed N70 `InventoryController`: all five fields and five executable
  methods now name the eight-context child-screen router, active screen,
  player/counterparty carousels, shared item-description panel, profile-derived
  widget construction, and render/input/activation delegation across the four
  real M3G/Mascot counterparts.
- Moved the named `GameState` item economy into an explicit M3G/Mascot shared
  layer because both software-renderer families use different item IDs and
  layouts. `ItemType` gives provenance-backed names to 24 of IDs 101-126 and
  leaves two blank-text entries unresolved. Six raw armor arrays are now
  typed bullet/radiation/anomaly defense and price records. Tests compare every
  enum/raw ID plus boundary values with original N70, English 6630, and K300
  bytecode.
- Began recovering *value* semantics, not just member names. Naming every field
  and method left the numbers flowing through those members unexplained, so the
  canonical tree now carries reviewed constant domains generated from recovered
  artifacts: `TextId` (165 UI string indices from the decoded English table),
  `DialogueSpeaker` (18 speakers cross-checked against `Hud`'s recovered
  name switch), `MapLocation` (13 IDs projected onto mission text 354+i),
  `ItemId`/`EquipmentSlot` (catalogue plus recovered slot assignment), and
  hand-reviewed `DialogueTriggerCode`, `InventoryContext`, `MainMenuContext`,
  `ListMenuContext`, `ConfirmationContext`, `LoadingContext`,
  `CharacterNodeId`, `EnemyVariant`, `CarouselContext`, `TradeRules`,
  `LevelLimits`, `LevelRecord`, `Z1Format`, `PngFormat`, `KeyCode`,
  `ScreenAction`, `WeaponSlot`, `ResourceAction`, `EnemyStance`, `SpriteId`,
  `DialoguePhase`, `CharacterAttribute`, `LoadingScreenMode`, `ListRedrawMode`,
  `MenuAnimationState`, `SpriteRunAnchor`, `CursorFrame`, `HudBarRow`,
  `ViewpointSlot`, `ImageSlot`, and `GlyphFormat` - 39 constant domains where
  the tree started with four. Auxiliary holders carry every added constant;
  original classes keep exactly the member set recovered from bytecode, so a
  new named value never changes a recovered class. The JSR-184 API
  stubs now carry the real `Material`, `PolygonMode`, `Texture2D`,
  `CompositingMode`, and `Image2D` constants, so recovered render code reads
  like ordinary MIDP source instead of raw mode numbers. The unwind
  started from the string table: strings name text IDs, text IDs name the menu
  and prompt tables, those tables name the activation contexts, and the
  contexts name the screen routes. Every `showScreen` route byte is now named.
  `DialogueTriggerCode` documents the five-way overload of one code range:
  inert, merchant tier, speaker ID, scripted event, or item ID.
- Locked value semantics with `just java-literals-check`. It regenerates the
  derived constant sources and validates every numeric literal in the canonical
  tree against `literals.toml`, which pairs reviewed domain rules with a
  per-file ratchet of literals still unexplained. The ratchet fails both on
  regression and on an unrecorded improvement, so new magic numbers cannot be
  introduced and progress must be locked in. Every non-structural literal in the tree - all 1,326 - is now explained by
  one of 22 reviewed rules, and the unexplained budget is empty. Rules
  enumerate the exact values they cover rather than accepting a range, so a
  newly introduced magic number fails the gate instead of being absorbed by a
  broad rule. That absorption was a real defect found by mutation-testing the
  validator, not a hypothetical. Quest, mission, kill, and pickup rewards are
  named per awarding event in `QuestReward`, so the Fence radio bargain reads
  `QuestReward.FENCE_RADIO_DEAL_XP` rather than a bare 70. Every raw `case` label is gone: all 450 now name a reviewed
  constant, including the per-speaker dialogue phase ordinals and the viewpoint
  slot indices.
  tree and comparing instruction semantics class by class. All 46 classes are
  instruction-identical to the pre-substitution build; only constant-pool
  indices move, which widens one `ldc` to `ldc_w`.
- Expanded executable behavior coverage from three classes to eighteen. The
  unit runner now compiles the whole canonical tree against the same
  declaration-only stubs the compile gate uses and exercises the item
  catalogue, equipment slot assignment, speaker tables, map-location
  projections, experience thresholds, sprite selection, glyph formatting,
  array helpers, serialized roles, trigger-code ranges, character model node
  IDs, enemy faction variants, and the inventory, loading, and list-menu
  context tables. Resource-dependent screens are
  reachable through a minimal documented fixture rather than shipped game data.
- Characterized how the 46 payloads differ from one another and wrote it up in
  `VARIATION.md`. There is no chronology to recover: every JAD declares
  `MIDlet-Version: 1.1.0`, so the corpus is a simultaneous device x language x
  lineage port matrix and "changed" only ever means "varies across the matrix".
  The whole behavioral variation surface is small: 18,198 method occurrences
  collapse to 1,593 distinct method shapes and 1,578 class occurrences to 541
  class shapes. Device dominates language about three to one - within the M3G
  lineage, same-language different-device pairs differ in a median of 23 class
  shapes against 8 for same-device different-language pairs.
- Added `tools/corpus/report_build_variation.py`, the missing pairwise primitive.
  Every existing mechanism was set-partition oriented and answered "these N
  builds share this body"; nothing answered "build A differs from build B in
  these ways". `--pair` names the differing classes, methods, and resources;
  `--axis` summarizes one axis with the others held fixed; and
  `--expand-shapes` reads a variant ledger, recomputes each shape group's
  archive set from the catalog, verifies it against the stored
  `archives_sha256`, and prints the readable names. That last mode fixes a
  write-only problem: ledger membership was locked as a hash over sorted
  archive names, so a reader could see that four builds shared a constructor
  but not which four. It verifies all 205 reviewed shape groups and 44
  method-presence sets across the 14 ledgers with zero mismatches, which is
  also an independent check on them. Three Mascot ledgers expand to nothing
  because `Application`, `GameCanvas`, and `LoadingScreen` are exact-common at
  every ordinal across all nine builds; the tool states that rather than
  printing a bare zero that would read as a failure to find anything.
- Obfuscated class letters are not comparable across builds. The obfuscator
  assigns them per build, and Russian and Czech N70 swap `i` with `j` and `k`
  with `l`, so comparing by internal name reported four false changes on each
  side. Cross-build tooling must match on class shape first and fall back to
  the name; the corrected Czech N70 delta is 8 genuinely changed classes.
- Closed the language axis end to end in
  `java/reconstruction/content/language-axis.toml`. Across all 23 same-device
  different-language pairs the changing resources are nearly a fixed set: `d`
  in 23/23 pairs, then `i10.png` (14), the manifest (9), `antirad.png` (3),
  `g2d` (2), and `i2.png` (2). Two facts make the axis smaller than it looks.
  The decoded string table is device-independent within a language - eight
  Russian and five Czech `d` packs decode to byte-identical text tables, and
  what differs between devices inside `d` is the font atlas and sprite tables.
  And `shape_sha256` canonicalizes string constants to `String:text`, so a
  translation is invisible to a method shape unless the number of string loads
  changes, which is why exactly two shapes corpus-wide are
  `localization-policy`. Czech is the exception that carries real code
  differences beyond localization.
- Resolved the enemy-skin anomaly: it is a content tier, not a language
  difference. Only 8 of the 20 M3G builds ship the four faction skins; the
  other 12 package and reference `pstalker.png` alone. Assets and bytecode
  agree in all 20 builds, so nothing is missing or unused. The split follows no
  axis - Czech, English, and Russian builds appear in both tiers, and the Nokia
  7370 ships a four-faction Russian build beside single-skin Czech and English
  builds for the same handset. `EnemyVariant.bodyTextureName` in the canonical
  tree therefore describes the four-faction tier only and does not generalize
  to twelve of the twenty M3G builds.
- Recorded localisation provenance in
  `java/reconstruction/content/localization.toml`. `_reference/localization/` is a
  derived artifact under a gitignored directory, so which build each language
  directory came from lived nowhere; it now records the source archive, the `d`
  blob SHA-256, and the hash and size of every extracted file.
- Every build row in `java/reconstruction/builds.toml` now carries `canvas_width`,
  `canvas_height`, `orientation`, and `canvas_evidence`, derived from the
  full-screen `/i<n>.png` images each build actually ships and re-derived by
  `tools/corpus/validate_java_builds.py`. The canvas is not always the handset screen:
  the LG M4410 and Motorola E398 builds draw a 176x208 canvas on a 176x220
  device, so `VARIANTS.md` records the handset and this records what the game
  draws. The LG C1100 pair ships no full-screen asset at all - its largest
  image is a 246x146 banner - so those two rows are marked `device-documented`
  and rest on `VARIANTS.md` alone. Two earlier heuristics were wrong and are
  worth not repeating: the most common size over all PNGs picks 3D texture
  dimensions, and the largest `i*.png` picks oversized banners.
- Made the content layer machine-checked with
  `tools/corpus/validate_content_policies.py`, wired into `just java-builds-check`. It
  recomputes each reviewed claim from the catalogs rather than trusting the
  document: the localisation source pack, both skin tiers from packaged assets
  and from bytecode string references independently, and every language-axis
  pair count. It also fails when a resource varies by language but is not
  recorded, so the axis cannot silently reopen.

- Surveyed cross-build *game logic*, not just presentation, using a
  discriminator the catalog already supported but nothing had used:
  `opcode_sha256` strips operands while `shape_sha256` keeps constants, so a
  method that matches on opcodes but not on shape has identical control flow
  and different numbers. 191 such pure-retuning groups exist corpus-wide; after
  classifying each by the build axis that determines its constants, the
  residue is where the gameplay content sits.
- Combat audio is three device tiers, now machine-checked in
  `java/reconstruction/content/weapon-audio.toml`. Eight builds (N70, 6111,
  6230i) give the pistol its own track 4 and the rifles track 1; four (6630,
  Z140V) play one track for every weapon; and eight (7370, E50, E60, E61) never
  reach the audio class from `fireWeapon` at all, so firing is silent. The
  silent tier is exactly the set that doubles the `applyDamage` vibration from
  100 ms to 200 ms, and each tier ships an audio set consistent with its code -
  6, 12/3, and 3 tracks. Every tier is complete across cz/en/ru. Three tracks
  alone do not force silence: Z140V ships three and still plays one per shot.
- Weapon recoil splits differently from audio, so the two must not be merged
  into one device profile. Sixteen M3G builds rotate the camera 6 degrees over
  200 ms and skip that animation entirely while `PlatformUtil.framesPerSecond`
  is below 10; the four 6630/Z140V builds have no animation at all and only
  settle the camera when the window expires.
- `reloadWeapon` clears the zoom flag in all 20 M3G builds but restores the
  un-zoomed field of view in only 15. Russian N70, the three 6630 builds, and
  Z140V leave the camera zoomed while the flag says otherwise. Czech N70
  restores it and Russian N70 does not, so this is one of the eight class
  shapes behind that pair's language delta.
- That survey exposed two defects in the canonical tree, both now fixed. The
  local in `GameState.fireWeapon` was named `damage`, but it is only ever
  passed to `AudioManager.play` - naming it damage would have told a Rust port
  that the pistol deals 4 damage when it actually selects a sound. It is now
  `gunshotSoundId`, and the new `SoundId` holder names all six N70 tracks from
  their call sites. Separately, `World.updateWeaponRecoilCamera` compared
  `framesPerSecond` against `LevelLimits.MAX_ENEMIES_PER_SECTION`, an unrelated
  constant that merely also equals 10; it now reads
  `RenderQuality.MIN_FPS_FOR_WEAPON_RECOIL`. Both were over-eager Layer 2
  substitutions, and the second is exactly the coincidental-value trap the
  working rules warn about.
- `just java-numeric-shape-check` currently reports 21 methods whose recovered
  arithmetic opcode order differs from the original, including
  `World.updateWeaponRecoilCamera` and `World.animateSublevelConnection`. This
  predates the naming work above - reverting the constant change leaves the
  diff byte-identical - and the recipe is not wired into any gate, so it fails
  silently unless run by hand. Worth either closing or gating deliberately.
- Mascot lighting is defined in code, not in data. `ag.java:59-63` builds
  `new Light(new Vector3D(), 2000, 2500)` and then calls
  `setAmbientIntensity(4000)`, which overwrites the constructor's 2500; the
  direction is the zero vector, so the directional term contributes nothing.
  The result is one white ambient at 4000/4096 = 0.977, applied to everything
  through `Effect3D.setLight` at eight call sites. Mascot reads section-header
  fields 5, 6 and 7 but uses only 7, the background colour, where the M3G
  builds construct their light from 5 and 6. The lineage's uniform flatness is
  therefore faithful, and any attempt to derive a Mascot light from the level
  data is reconstructing something the original never read.
- Exactly one light per section animates, and the selector is a bit mask, not
  a modulo: the recovered condition tests `simulationTimeMillis & 1000`. The
  distinction matters because a modulo would cycle through the section's
  lights while the mask toggles a single one.
- Enemy skins are chosen by a tier keyed on the level path, and the same tier
  governs type-4 interactive characters, which take their skin from the level
  object registry. Only eight of the twenty M3G builds package all four
  `p*.png` faction textures; the other twelve ship `pstalker.png` alone. In
  those single-skin builds the bytecode does not tolerate the missing files,
  it substitutes: `applyInteractiveCharacterTexture` binds the literal
  `"pstalker.png"` and `loadInteractiveCharacterModel` no longer receives an
  object id, the same rewrite that flattened the enemy variant table into one
  constant. The registry itself is byte-identical across the lineage
  (`sha256:a827b319...`), so it still names `pbandit`/`pkiller`/`psoldier` for
  objects a single-skin build cannot draw.
- The shipped menu music is scored for koto (GM 107 on two channels), synth
  strings and string ensemble (51, 49), synth bass (38), two flutes (73),
  muted and overdriven guitar (29, 30) and a drum kit, at 70 bpm across 11
  tracks and 696 notes, with a maximum polyphony of 4. The overdriven guitar
  alone carries 256 of those notes, which is why rendering it as a naive
  square wave dominated the result.
- The browser and desktop hosts play that synthesized menu track at level 60
  while leaving the recovered 80-normal/50-ducked gameplay levels unchanged
  (2026-08-18). This is a reviewed presentation balance: equal linear peak
  gain made the continuous MIDI mix sound louder than the sparse AMR effects,
  and JSR-135 does not preserve the N70 device's level-to-loudness curve.
- `levels/l0` is two disjoint rooms in one coordinate space: `l0s0` spans
  x[-20,30] with 17 placements and no enemies, `l0s1` spans x[220,270] with
  12 placements and exactly two, both at y[0,30] and z[-10,20]. `l0s0`'s
  viewpoint 1 connects to `l0s1`'s viewpoint 0 and back again, and the
  arrival viewpoint clamps yaw to a 44/51-degree window. Both sections declare
  the same background colour, `0x4A749F`.
- No level in the corpus gives its sections different background colours,
  which is what makes a single clear colour well defined when the museum draws
  a whole level at once. A corpus test reads this from the archive rather than
  asserting it from memory.
- Sections are laid out as a disjoint map rather than stacked on one origin.
  On the nine-section level none of the 36 section pairs overlap in the
  ground plane, and the sections that share an x range are separated in z.
  Sky meshes are not universal: the eleven-section level places exactly one,
  so most of its sections are interiors that show only the background colour.
- A JavaScript exception raised inside a wasm import traps the module where it
  stands and unwinds **no Rust destructor**, so any `RefCell` guard the frame
  was holding stays taken for the life of the page. That turned one missing
  browser API into a dead session: `navigator.vibrate` is undefined on desktop
  Firefox and Safari rather than merely ineffective, `web_sys`' shim calls it
  bare, and the recovered `applyDamage` asks for a pulse on every hit the
  player takes. `l0s1` holds the campaign's first enemies, so the first bandit
  shot ended the page: the animation-frame loop was never rescheduled and every
  later entry point panicked with `RefCell already mutably borrowed`. Chromium
  hid it by exposing `vibrate` as a no-op, and the transliteration never goes
  near a browser. Two rules follow: reach optional browser APIs through
  reflection so a missing or throwing method is a refusal rather than a trap,
  and never hold a borrow across a host call.
- Audio can be oracle-compared for its decisions and not for its sound. The
  menu-audio oracle drives the transliteration and the modern chrome through
  boot, into the settings screen and back, and compares their MMAPI decisions:
  track choice, starts, and stop-and-rewind pairs. Its recovered baseline still
  pins menu playback at level 80; the modern host's reviewed level-60 balance is
  an intentional presentation divergence normalized only at the structural
  comparison boundary, while independent assertions pin both raw levels and
  the shipped looping/no-rewind policy. Timbre is not comparable at all: the transliteration renders MIDI
  by spawning `timidity`, whose output belongs to the installed patch set
  rather than to the game, so a PCM comparison would fail on a different
  soundfont and pass on a wrong melody.

## Next

**The Firefox/WebGL2 golden gate is repaired (2026-08-16) and every
"goldens byte-identical" claim recorded here before that date should be
read as unverified.** It had been passing vacuously twice over.
`magick compare -metric AE` reports scientific notation for large counts
and the harness parsed it with `parseInt`, so `3.5848e+09` became `3` and
cleared a 626-pixel budget. Fixing the parse exposed the deeper defect:
`AE` does not return a pixel count at all — it returned roughly 5,700
times the image's 625,100 pixels, so no budget expressed in pixels could
ever have meant anything. The comparator now constructs the count itself
from a threshold mask, the tolerance is exactly zero, and the gate has
been shown to fail on a one-pixel perturbation before being trusted. The
baselines were regenerated under review rather than blindly: they
predated the 2026-08-13 sRGB double-encode fix, whose signature is
visible in them as `srgba(22,29,22)` where the current render gives
`srgba(2,3,2)`, and they still showed pre-normalization archive names in
the build dropdown. Independent evidence that the current render is the
correct one: the CPU reference snapshots pass, the WebGPU tests assert
byte-identical GPU-versus-CPU composites, and the native l0 frame was
checked against the recovered game's own emulator output.

**A third vacuous gate turned up on 2026-08-17**, which is now the
running count. A native test asserted that whole-level scope draws the
neighbouring rooms a section frame culls; with the sky hidden in both
scopes the two captures differed by 0 of 585,728 bytes, so it had been
measuring sky visibility under a neighbouring-room name. The standing
rule holds: perturb the input and watch a gate go red before believing
any result it reports.

**The 23 museum visual views have no committed baselines.** Only three
`chromium-webgl2-swiftshader` PNGs are tracked under
`web/tests/browser/snapshots/`, and those are `encyclopedia-*` shots of
static site-export images, so they exercise no browser GPU path at all. The
`museum.visual.spec.ts` views would be *created* rather than compared if
that project could run, which it cannot in the development environment
("no WebGPU or WebGL2 adapter"). Nothing regressed silently through the
2026-08-16 sRGB surface-format fix — there was never a gate there to
regress — but the museum's browser rendering is unbaselined and should be
given real baselines where an adapter exists before release. Discriminating
coverage that does run today: the WebGPU play test's byte-identical
GPU-vs-CPU composite (an sRGB pick fails it by roughly +48/255), and
`crates/stalker-gpu/tests/surface_color_space.rs`. The Firefox/WebGL2
goldens confirm no regression but cannot discriminate the fix, since their
pre-fix baselines still match — proving that backend was never on the sRGB
path.

**Release-phase decisions pending** (see `docs/MODERN_ENGINE_PLAN.md`): glyph
coverage for the Belarusian and Ukrainian drafts and for the Polish locale now
being added, and native review of the drafts' 12 flagged messages. The
menu-music curve is now a reviewed host policy: synthesized MIDI uses level 60
and gameplay retains the recovered 80-normal/50-ducked levels.

**The synth's timbre is no longer a placeholder (2026-08-17).** The
oscillators were naive square, sawtooth and triangle at 22.05 kHz, which
put most of their harmonics above Nyquist to fold back as inharmonic
aliasing — audible as the "corrupted" music a playtest reported. They are
PolyBLEP-corrected now and render at 44.1 kHz, with an envelope per GM
family so plucked and struck families decay instead of sustaining, and a
GM drum map. Loudness targets RMS rather than peak: the track normalizes
to 0.160 and rounds off the one full-ensemble transient with a soft knee,
where peak normalization had scaled the whole song down six decibels to
fit it. Measured RMS moved from 0.1897 to 0.1503, which is the other half
of the same playtest complaint. The timbre is still an approximation of a
device synthesizer no build carries, and it cannot be oracle-compared:
the transliteration plays MIDI by spawning `timidity`, whose output is a
property of the installed patch set rather than of the game.

**Every engine event needs a live consumer, and one did not have one.**
The recovered `World.expireTimedWorldMode` has two arms, `DEATH` and
`ENDING`, both running `unloadGameplayAndReturnToMenu()`. The modern
engine leaves unloading and screen ownership to the host and reports
`GameEvent::GameOver` / `CampaignCompleted` instead — and nothing
consumed either, so a dead player sat in `PlayMode::Death` forever,
repainting the death screen and refusing every key. This is the loot
freeze's class mirrored: an event with no consumer rather than a command
with no producer. `chrome_coverage.rs` now gates both directions with an
exhaustive match, so a new variant breaks the build.
`GameEvent::EndingTriggered` remains unconsumed: the recovered ending
sets `playerCount = 0` at Ghost's final node (`GameState.java:2638`), so
a finished campaign should lose its continue row and currently does not.

**A freeze on entering `l0s1` in the browser `/play/` page is open.**
It happens immediately after the loading step, before any combat. The
transliteration walks the same connection without freezing and the
desktop build is unchecked, which points above the engine: a
`GameSession` plus `PlayChrome` fuzz over all 17 levels, 40 seeds and
6,000 frames found no panic and no hang, while the browser path adds the
render bundle, image decodes, texture uploads and the resident level
partitions, where a Rust panic traps wasm and stops the frame loop.

**Layer 2.5 is closed (2026-08-13): the canonical tree matches the
bytecode's numeric shape.** Naming completeness and literal accounting do
not imply that
the recovered source computes what the original computed. A reconstruction can
type-check, compile, pass every existing gate, and still be wrong.

Confirmed instance, now fixed: all five `Camera.setPerspective` call sites read
`MainMenuScreen.logicalWidth / MainMenuScreen.logicalHeight` with two `int`
fields. That is integer division — `176 / 208 == 0`, widened to `0.0f`. The
original bytecode widens each operand independently and divides in float
(`i2f, i2f, fdiv`), giving `0.846f`. JSR-184 rejects a non-positive aspect ratio
(Nokia's own m3gcore raises `M3G_INVALID_VALUE` for `aspectRatio <= 0` and leaves
the projection unset), so the reconstruction converted a working camera into a
thrown `IllegalArgumentException` that `GameplayScreen.updateAndRenderFrame`
would silently swallow, skipping the rest of the frame's simulation.
`CanonicalBehaviorTest.testCameraProjectionArguments` now guards it.

`just java-numeric-shape-check` (`tools/java/validate_java_numeric_shape.py`)
generalises the check: it recompiles the canonical tree and compares the ordered
arithmetic, conversion, and comparison opcodes of every method against the
original class files. Those opcodes survive renaming, constant substitution, and
enum introduction, but not a lost widening. Current state:

```
compared 402 methods across 35 classes; 0 ambiguous, 18 reordered (all reviewed), 0 with different arithmetic
```

The check runs inside `just check` via `java-check`. The five formerly
different-arithmetic methods are fixed and guarded, the seven ambiguous
entries were arity-only overload pairs resolved by reviewed pairings (the
validator now compares the named body and fails if a delegating adapter
grows numeric opcodes), and the reordered review caught and fixed the
`World.animateSublevelConnection` float-grouping defect with bit-exact
guards on both the Java and Rust sides. Remaining recorded leftover:
per-basic-block ordering verification. Classification tables and detail:
`docs/PORT_PROGRESS.md`.

Transliterating `GameState`/`World` is no longer blocked on arithmetic
trust.

**TODO (Layer 3): execute the recovered N70 code paths, not just load them.**
Layer 2 is finished - every literal and local in the canonical tree is named or
explained, and `just java-literals-check` fails on any new unexplained value.
Layer 3 is the open half of the same claim.

Where it stands: `run-units.sh` compiles the whole tree and exercises all 35
classes, but rendering and resource classes are only entered through their
pure-logic paths. Executing their real draw paths was probed and is closer than
it looks - with a resource fixture in place, **12 of 18 screen `render` methods
already run end to end** against the declaration-only `Graphics` stub. The
remaining blockers are specific and fixable:

- `BitmapFont.numberSpriteIds` needs `initializeNumberSpriteIds()` to have run,
  otherwise the digit sprite tables are null. This blocks `EquipmentScreen`,
  `CharacterScreen`, `TradeScreen`, and `InventoryController`.
- `ScrollableTextScreen.renderHeaderText` needs header and content bounds plus a
  non-empty text record, or it indexes -1.
- The item screens need `GameState.inventoryItemIds`, `merchantItemIds`,
  `pickupItemIds`, and `equippedItemIdsBySlot` populated.
- **Care needed:** a synthetic text table can hang `BitmapFont.wrapText`. The
  recovered loop relies on corpus invariants when choosing
  `min(space, newline)`, so a fixture whose records contain no break glyph does
  not terminate. Give every synthetic record a trailing space glyph, and run the
  suite under a timeout so a regression here fails instead of hanging CI.

What this cannot prove without more: pixel-level draw correctness still needs a
Java ME runtime with the real resource pack, which is item 4 below. Executing
the bodies against stubs proves the recovered control flow and layout maths run;
it does not prove the output matches the device.

1. Continue the full Java preservation pass class-by-class across every build:
   add machine-checked variant ledgers and focused source evidence, then move
   exact-common behavior into the clean composed tree with typed lineage,
   device, content, persistence, and renderer policies. ResourceManager and
   LoadingScreen, Application, and GameCanvas are now complete cross-build
   evidence models; the screen/HUD call graph is the next composition boundary.
2. Extend the complete exact-build, portal-aware level scene API with recovered
   collision/navigation boundaries and gameplay-controlled spawn visibility.
   Validate portal camera direction against Java ME reference footage when it
   becomes available. Reuse this assembly layer in the future desktop Rust
   runtime. (The top-down map view was removed on 2026-08-16; levels open in
   the whole-level 3D scope instead.)
3. Capture matching camera poses from a Java ME reference runtime or original
   footage and compare them with the deterministic Z1 baselines. Validate the
   recovered ambient/omni/spot light result and add the remaining M3G specular
   material term; the current diffuse room lighting is evidence-backed but not
   yet reference-image matched.
4. Capture matched Mascot vendor-runtime poses and timing to validate skeletal
   transforms, visibility patterns, blend equations, and the explicit 30 fps
   museum preview rate.
5. Investigate faithful Yamaha MA/FM synthesis separately from the available,
   explicitly labeled SMAF-to-MIDI approximation.
6. Every JADX local variable in the canonical tree is now semantically named:
   the 3,191 `i2`/`bArr`-style references are gone, and each rename was proved
   inert by recompiling and comparing instruction semantics class by class.
   That comparison also caught two real defects. A field rename had leaked into
   the level resource path when the tree was first generated, so `parseLevel`
   opened `/enemyModelLoadingActive0` instead of `/l0` and no level could ever
   load; every string literal in all 35 classes is now checked against its
   decompiler snapshot. A second leak during this pass would have collapsed the
   map-travel interpolation, and was caught the same way.
7. All 35 canonical classes are loaded and exercised by the behavior suite,
   confirmed with `-verbose:class`. Coverage is at class granularity: every
   class runs, but rendering and resource classes are exercised through their
   pure-logic entry points rather than their full draw paths, which still need
   real game data or a device.
8. Close the device axis the way the language axis was closed. Canvas geometry
   is now recorded for all 46 builds, but key maps, input timing, and audio
   policy are not, and the device axis is the one that moves most. The evidence
   tool exists now, so this is navigable: `just build-axis device` names what
   varies with language and lineage held fixed.
9. Extend semantic naming past the eight reviewed archives. 38 of 46 builds
   have no entry in `symbols.toml`, so a cross-build difference can be located
   but not described - the language-axis class rollup is mostly `<unnamed>` for
   exactly this reason. Relatedly, 71% of methods have no variant ledger; the
   14 ledgers cover six classes.
10. Decode localized glyph tables.
11. Validate rendering behavior against a Java ME reference runtime or captured
   gameplay.

## Open questions

- **Which viewpoint does a new game actually start at?** `/l0` begins
  `03 4c 01 01 01 02`; `parseLevel` skips 2, discards 1 and decrements the next
  two, giving section 0, **viewpoint 0** at `(-5, 1.6, 7)`, yaw -18.43 deg.
  Three independent derivations agree on that: the Rust transliteration,
  `stalker-scene`'s `initial_section_index`/`initial_viewpoint_index` from the
  same header bytes, and the checked museum baseline
  `level-l0-player-start.png`. The two yaw formulas agree exactly too -- the
  recovered `orientationSign x acosDegrees` and `stalker-scene`'s closed-form
  `atan2`. But the FreeJ2ME-Plus capture
  `_reference/java-me-captures/06-world-player-start.png` visually matches
  **viewpoint 1** at yaw 159 deg: a wide road running away centrally, trees to
  both sides. So either something between the opening narrative and the capture
  moves the player in a way none of the three implementations models, or the
  emulator's start differs. Nothing in `advanceWorldMode`, `resetActiveSublevelState`
  or `loadLocation` writes `currentConnectionIndex`; its only other writer is
  the input-driven `tryEnterSublevelConnection`. The cheapest way to settle it
  is one more emulator capture with the viewpoint index logged.
- ~~What language is used by the unprefixed legacy downloads?~~ **Answered
  2026-08-16: all ten are English.** Their decoded text tables match known
  English builds exactly and no table group mixes languages; three ship a `d`
  pack byte-identical to an English build; none touches the Cyrillic-only
  glyph page; and the alphabet each ships in slot 60 is Latin. Recorded per
  build as `language_evidence` in `java/reconstruction/builds.toml`.
- Which remaining Z1 blend, lighting, and color-space details differ from a
  Java ME reference renderer, especially on translucent materials?
- How closely does the recovered M3G light setup match a reference runtime, and
  what remaining difference comes from the unimplemented specular term?
- Which non-M3G lineage best preserves behavior missing from the M3G builds?
- Can an existing JSR-184 implementation run these builds accurately enough to
  serve as a live reference on Linux?
