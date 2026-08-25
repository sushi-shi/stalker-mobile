# Repository tools

Tools are grouped by the subsystem whose state they inspect or produce:

```text
tools/
  audio/             codec oracles for the recovered audio decoders
  corpus/            original-archive catalogs, decompilation, and variation
  java/              named Java build, generation, and validation
  originals/         evidence-directory verification against builds.toml
  package/           deployable-artifact profile verification
  rust/              Rust tree hygiene validators
  transliteration/   Java↔Rust oracles, audits, and Java ME frame harness
  rendering/         deterministic renderer snapshot workflows
  tests/             unit tests for the active toolchain
  archive/           retired implementation history; never imported
```

User-facing entry points remain recipes in the root `Justfile`. Scripts may
import helpers within their own group; cross-group orchestration belongs in a
`just` recipe rather than an implicit import.

Obsolete tools are moved to [`archive/`](archive/README.md) and
must have no active recipe, import, or test-suite dependency.
