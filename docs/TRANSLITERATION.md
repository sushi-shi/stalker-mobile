# Java-to-Rust transliteration contract

This is the binding guide for **implementation #1** of the Rust game: a strict,
mechanical transliteration of `java/src/main/java/`.

Implementation #1 exists to be *provably the same program*, not to be good Rust.
A second implementation will follow that is written the way Rust is meant to be
written — entity system, arena/static allocation, real ownership. Impl #1 is the
executable specification impl #2 is validated against, so its only virtues are
fidelity and speed of construction. Do not make it pretty. Do not refactor it.

Every rule below exists because breaking it silently changes behaviour.

## Scope

| Layer | Crate | Style |
| --- | --- | --- |
| Game classes | `stalker-game-xlat` | Transliteration; this document |
| Device runtime | `stalker-me` | Idiomatic Rust implementing the Java ME contracts |
| Java primitives | `stalker-jvm` | Idiomatic Rust implementing JVM semantics |
| Host | `stalker-linux` | Idiomatic Rust |

Only `stalker-game-xlat` is transliterated. The layers beneath it are ordinary
Rust whose *observable behaviour* must match the Java ME / JVM specification.

## The single most important rule

**Java promotes `byte` and `short` to `int` before arithmetic.** A cast back is
a narrowing of an `int` result, not saturating byte arithmetic.

The canonical tree has 211 `(byte) (...)` and 129 `(short) (...)` narrowing
sites. Every one of them must widen first:

```java
// World.java:2281
visibleUndefeatedEnemyCount = (byte) (visibleUndefeatedEnemyCount + 1);
```
```rust
g.world.visible_undefeated_enemy_count =
    (g.world.visible_undefeated_enemy_count as i32 + 1) as i8;
```

Writing `count + 1` on an `i8` is wrong twice over: it panics at 127 in debug
builds, and wraps at a different width than Java in release. `as i32` first,
`as i8` last, always.

Same for `short`:

```java
moneyBalance = (short) (moneyBalance + ((chainArmorJacketStats.price() * marginPercent) / TradeRules.PERCENT_SCALE));
```
```rust
g.game_state.money_balance = (g.game_state.money_balance as i32
    + ((chain_armor_jacket_stats.price() as i32 * margin_percent as i32)
        / trade_rules::PERCENT_SCALE)) as i16;
```

## Primitive mapping

| Java | Rust | Notes |
| --- | --- | --- |
| `boolean` | `bool` | |
| `byte` | `i8` | signed; `byte[]` is `Vec<i8>`, **not** `Vec<u8>` |
| `short` | `i16` | |
| `int` | `i32` | |
| `long` | `i64` | |
| `float` | `f32` | |
| `double` | `f64` | |
| `String` | `String` | only used for texture/resource names and RMS store names |
| `T[]` | `Vec<T>` | fixed length after construction; never `push` unless Java does |
| `T[][]` | `Vec<Vec<T>>` | `new T[a][]` leaves rows unallocated — model as `Vec<Vec<T>>` with empty rows, or `Vec<Option<Vec<T>>>` if nullness is observable |
| `Vector` | `Vec<T>` | 48 sites, all homogeneous; element type comes from the call sites |
| reference | `Option<Handle>` | see *Ownership* |
| `null` | `None` | |

`byte[]` as `Vec<i8>` matters: `BitmapFont` compares glyph bytes against
negative sentinels, and `ResourceManager` reads signed sprite transforms. Using
`u8` changes comparison results. Convert at the I/O boundary only.

## Arithmetic

| Operation | Rule |
| --- | --- |
| `+ - *` | `wrapping_add` / `wrapping_sub` / `wrapping_mul`. **Never bare operators on integers.** A debug-only panic where Java wrapped is a divergence, and release-mode silence hides it. |
| `/` | `java_div(a, b)` helper: `i32::MIN / -1` yields `i32::MIN` in Java and panics in Rust |
| `%` | `java_rem(a, b)`: same overflow case; sign-follows-dividend already matches |
| `<<` `>>` | `wrapping_shl` / `wrapping_shr`. Java masks the count to 5 bits for `int`, 6 for `long`; Rust panics or is UB. |
| `>>>` | `((x as u32) >> (n & 31)) as i32`. Five sites, all in `BitmapFont`. |
| `&` `\|` `^` | direct |
| int → float widening | explicit `as f32`, **preserving parenthesisation** |

Operation order and parenthesisation are load-bearing for floats. Java's
`(6.0f * elapsedMillis) / 200.0f` is not `6.0f * (elapsedMillis / 200.0f)`.
Transcribe the expression tree exactly.

Rust does not contract `a * b + c` into an FMA by default and neither does Java,
so the two agree — but never write `mul_add` in transliterated code.

`(float) Math.sqrt(x)` becomes `(x as f64).sqrt() as f32`. Keep the round-trip
even where it is provably equal to `f32::sqrt`, so review does not have to
re-derive that each time.

## Integer division that produces a float

Watch for `int / int` feeding a `float` parameter — and **check the bytecode
before believing either reading**. This is where the reconstruction was wrong,
and where a transliteration would have inherited the error.

The canonical tree read:

```java
setPerspective(50.0f, MainMenuScreen.logicalWidth / MainMenuScreen.logicalHeight, 0.1f, 10000.0f);
```

Both fields are `int`, so that is integer division: `176 / 208 == 0`, widened to
`0.0f`. The original bytecode is not that:

```
getstatic y.c:I   // logicalWidth
i2f               // widened individually
getstatic y.d:I   // logicalHeight
i2f               // widened individually
fdiv              // float division -> 0.846f
```

Each operand is widened *before* the division. The aspect ratio is 0.846, and
JSR-184 rejects a non-positive one outright, so the reconstruction would have
turned a working camera into a thrown `IllegalArgumentException`. All five call
sites were corrected; `CanonicalBehaviorTest.testCameraProjectionArguments`
guards the reachable one.

The general lesson: **a plausible-looking decompiled expression is not
evidence.** Numeric shape is checked mechanically for every recovered method by
`tools/java/validate_java_numeric_shape.py` (`just java-numeric-shape-check`), which
compares the ordered arithmetic and conversion opcodes of the recompiled
canonical tree against the original class files. Run it before transliterating a
class, and treat any reported difference for that class as a blocker.

## Statics and ownership

Java statics become fields on one `Game` struct. Methods become **free
functions** taking `g: &mut Game`, not `impl Game` methods — `self` methods
conflict as soon as a method needs two sub-structs at once.

```java
public final class World {
    public static byte currentSublevelId;
    public static void updateWorld() throws Exception { ... }
}
```
```rust
pub struct WorldState {
    pub current_sublevel_id: i8,
}
pub fn update_world(g: &mut Game) -> Result<(), JavaError> { ... }
```

`transliteration/audits/generated/ownership.tsv` assigns every one of the 667 Java fields to an owner
and a Rust type. It is generated from `mappings.tiny` and reviewed. Consult it
before porting a class; do not invent a field's home.

A Java static has one persistent Rust owner. Host sessions, screen routers and
HUD runtimes may borrow that field or construct an immutable frame-local view;
they must not store a second copy or use copy-in/copy-out publication.
`just port-state-ownership-check` compares all 667 reviewed Java fields with
the declared persistent Rust structures: 533 have a direct structural match
and 134 have an explicit reviewed constant, aggregate, container, threaded, or
host representation. It also reverse-scans Java-shaped Rust fields and retains
targeted negative guards for the historically dangerous mirrors. When behavior depends on a call reaching
that owner, add a reviewed original-to-production path under
`transliteration/audits/call-graphs/`; a direct function oracle is not evidence that the live
game calls it.

Ownership is not semantic equivalence. `just port-method-audit-check` therefore
has a separate 1,350-declaration denominator covering every javac field,
including the named constant classes, and qualified syn fields, statics,
module/associated constants, and enum discriminants. A reviewed declaration
must crosswalk every declaration/value node or identify the already-crosswalked
constructor/class-initializer operation that supplies it. This is reported
separately from the 458 executable-body denominator; neither count may be
described as complete until its own numerator reaches its denominator.

The Java denominator is necessary but not sufficient: Rust may factor an
inline Java expression into a new helper, add an oracle adapter, or retain a
host-facing function that has no Java method of its own. A caller hash proves
only that the helper is called; it does not prove the helper body. Run
`just port-rust-function-audit` for the reverse production-function inventory.
It excludes `#[cfg(test)]` items before hashing and reports fully semantic,
partially selected, reachability-only, and unmapped functions separately.
Every gameplay helper must become part of the relevant Java body crosswalk;
genuine trace/host adapters must eventually have an explicit reviewed
port-only classification. Until that reverse denominator is closed, a
458/458 Java body result is not a complete two-program AST comparison.

Candidate-only constants extracted from a Java body are dependency-closed too.
If a Rust function references a constant declared in the same module, that
constant must be a semantic target of that same Java-body crosswalk unless it
already directly represents a reviewed Java declaration. It is not sufficient
for some other body to have reviewed the constant once: two Java methods may
contain different literals even when the resulting direction, branch, or
sampled output happens to coincide. `just port-method-audit-check` rejects such
an unbound local constant dependency.

Object references become handles into arenas held by `MeRuntime`:

| Java type | Rust |
| --- | --- |
| `javax.microedition.m3g.Node` and subclasses | `NodeId(u32)` into `me.m3g.nodes` |
| `javax.microedition.lcdui.Image` | `ImageId(u32)` into `me.lcdui.images` |
| `javax.microedition.media.Player` | `PlayerId(u32)` |
| `Screen` (interface) | `ScreenId` enum tag; `instanceof` becomes a tag comparison |

Handles reproduce Java reference semantics — aliasing, `null`, cycles — without
`Rc<RefCell<_>>`. Setting a field to `null` is `= None`; it does not free.

### The one accepted structural deviation

`Hud.graphics` and `GameCanvas.currentGraphics` are statics holding the live
`Graphics`. In Rust the framebuffer cannot be both owned by `MeRuntime` and
aliased by a static, so `&mut Graphics` is threaded explicitly through the
Hud/screen call chain. Nothing else about the call shape changes. Any *other*
deviation must be recorded in `docs/PORT_PROGRESS.md` before it is written.

## Class initialisers

Seven classes have `static { }` blocks: `Hud`, `GameplayScreen`,
`ResourceManager`, `UiLayout`, `Z1MeshLoader`, `AudioManager`, `World`. Several
also have non-trivial static field initialisers that run at class-load time —
`ResourceManager.bootstrapInput` opens `/d` from the JAR the moment the class is
first touched.

Model each as an explicit `pub fn class_init(g: &mut Game)`, and call them from
`Game::new()` **in the order the JVM would trigger them**. That order is
observable: `Application`'s constructor reads `ResourceManager.images[...]`,
which forces `ResourceManager`'s initialiser, which opens the data pack. Record
the derived order in `docs/PORT_PROGRESS.md` and assert it with a test that logs
initialiser entry.

Java's lazy, once-only, first-use semantics are not reproduced — only the
resulting order. If a class initialiser turns out to be observably lazy, that is
a finding, not a licence to improvise.

## Exceptions

`stalker_jvm::JavaError`:

```rust
pub enum JavaError {
    NullPointer, ArrayIndexOutOfBounds { index: i32, length: i32 },
    Arithmetic, IllegalArgument(&'static str), ClassCast,
    Io(String), RecordStore(String), Media(String),
}
```

- A method the original wraps in `try { } catch (Exception e) { … }` returns
  `Result<_, JavaError>`, and the call site does exactly what the catch block
  did — usually log and continue.
- A method the original does **not** guard may panic. That is faithful: the
  MIDlet would have died too.
- Inside a guarded region, array access goes through `jget!` / `jset!`, which
  return `Err(ArrayIndexOutOfBounds)`. Outside one, index directly.

Getting this wrong in either direction changes control flow. `setPerspective`
with a zero aspect ratio is thrown from inside `GameState.update()` and caught by
`GameplayScreen.updateAndRenderFrame`, which skips the remainder of that frame's
simulation. A Rust version that clamps the aspect ratio, or that panics, is a
different program.

## Preserved defects

Every one of these is deliberate. Each gets a comment naming the Java file and
line and, where one exists, the `literals.toml` rule that explains it. A reviewer
who "fixes" one has broken the port.

| Site | Defect |
| --- | --- |
| `World.java:1935,1994,2325` | `& 1000` where `% 1000` was intended (1000 is `0b1111101000`) |
| `PlatformUtil.java:112` | `framesPerSecond = frames * elapsed_ms / 1000`, where the rate is `frames * 1000 / elapsed_ms`. Confirmed against bytecode (`i2l lmul ldiv l2i`). The two agree when the sample window is exactly 1000 ms and the loop only samples just past 1000 ms, so the error is small but grows with the window — it is a real defect, not a catastrophic one. |
| `World.java:1941` | frame-rate branch compares against `LevelLimits.MAX_ENEMIES_PER_SECTION` |
| `GameState.updatePlayerLevelFromExperience` | the top band uses `Math.min(10, playerLevel)` where every other band uses `Math.max`, so crossing 1230 experience *cannot* promote anyone -- level 10 is unreachable. Verified against retail by the `progression` oracle scenario, which shows the climb sticking at 9 forever. |
| `AudioManager.java:46` | `play()` calls `stop()` first — only one sound at a time |
| `ResourceManager` | composite-part reference masked `0x7fff` when drawing, `0x007f` when measuring bounds (`docs/FORMATS.md`) |
| `GameplayScreen.java:12-21` | constructor allocates a `Random` and three `IntervalTimer`s that are never retained |
| `GameplayScreen.java:70` | class initialiser constructs an `ArithmeticException` and discards it |

## No-ops

`System.gc()`, `Thread.yield()`, `e.printStackTrace()`, and the discarded
`StringBuffer` in `PlatformUtil.recordFrame` become nothing or a log line.

One exception: `World.releaseCurrentSublevelRuntime` interleaves `System.gc()`
between ordered field clears. `Drop` makes the frees deterministic in Rust, but
keep the **clear order** — it determines the order children are removed from the
scene graph.

## Timing

`System.currentTimeMillis()` never appears in transliterated code. It routes
through `stalker_platform::Clock`:

```rust
pub trait Clock { fn current_time_millis(&self) -> i64; }
```

`WallClock` in production; `VirtualClock` in traces and tests, advanced
explicitly so a run is reproducible. `World.updateClocks` keeps its
`min(250, delta)` clamp, its negative-delta guard, and its `simulationPaused`
gate verbatim — they are the reason the game degrades the way it does on a slow
device.

## Naming

Rust `snake_case` for the canonical tree's `camelCase`, mechanically. Constants
stay `SCREAMING_SNAKE_CASE`. Keep the canonical semantic names — they are
reviewed evidence recorded in `mappings.tiny`, not suggestions. Do not rename,
do not abbreviate, do not "improve" a name during transliteration.

Each ported file opens with a provenance header:

```rust
//! Transliterated from `java/src/main/java/defpackage/World.java`
//! (original `ah.class` in `Stalker_ru_nokn70.jar`).
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
```

## Review

One implementer, two adversarial reviewers, one fixer, per class. The reviewers'
brief is not "does this look right" but **"find an input for which this Rust
produces a different value than that Java"**. Reviewers get the canonical source,
the CFR snapshot under `_reference/java-reconstruction/snapshots/`, and `javap` output — not
just the Rust diff.

Bugs that this shape of review is meant to catch, and that a compile will not:

- Eager evaluation where Java was lazy (`a || b`, `a && b`, ternaries).
- Narrowing applied at the wrong point in an expression.
- A `Result` swallowed where Java propagated, or propagated where Java swallowed.
- Field write order differing inside a method with aliasing.
- `i8`/`u8` confusion at a comparison against a negative sentinel.

## Verification

A class is not done when it compiles. It is done when:

1. Its `CanonicalBehaviorTest` assertions pass in `stalker-game-xlat`.
2. Its fields appear in the per-frame trace and match the JVM recording byte for
   byte, per `docs/PORT_PROGRESS.md`.
3. Every deviation is recorded.

Compilation is not equivalence.
