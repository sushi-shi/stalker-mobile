# Executable specification

This directory contains the existing strict Java-to-Rust transliteration and
the evidence used to audit it. It is kept separate from the future idiomatic
Rust game so that behavioral fidelity and production architecture remain two
different claims.

- `crates/stalker-game-xlat`: translated game classes.
- `crates/stalker-jvm`: Java language semantics used by the translation.
- `crates/stalker-me`: Java ME runtime contracts and state.
- `crates/stalker-platform`: narrow host capability traits.
- `apps/stalker-xlat-runner`: the existing native reference executable (Cargo
  package `stalker-linux`).
- `tools/stalker-ast-audit`: structural Java/Rust comparison support.
- `tools/stalker-gameplay-oracle`: the live-path gameplay and campaign
  differential harness against the modern engine.
- `tools/stalker-dialogue-oracle`: the dialogue-graph differential harness.
- `audits`: reviewed method mappings, call graphs, reachability rules, and state
  ownership records.

Code outside this directory may use the transliteration in tests and comparison
tools. The future production runtime should not depend on it at runtime; both
implementations should instead be checked against shared behavioral fixtures and
oracles.
