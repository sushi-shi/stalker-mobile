# Reviewed reconstruction data

This directory contains the small, human-reviewed inputs behind the buildable
source in [`java/`](../README.md). It is not a copy of the original or generated
decompiler output.

```text
java/reconstruction/
  builds.toml       complete 46-payload build manifest
  symbols.toml      reviewed cross-build semantic identities
  mappings/         baseline names, literal ledger, and numeric-shape ratchet
  variants/         reviewed method/signature shape ledgers
  content/          localization, skin, audio, and content policies
  lineages/         lineage-boundary notes
  devices/          device-policy notes
  shared/           cross-lineage conformance-model notes
```

Generated catalogs, snapshots, and focused decompiler output remain ignored
under `_reference/`; original distributions remain under `_originals/`.
Anyone with the original JARs can regenerate those intermediates. Candidate
symbol matches never become accepted mappings without review. `just java-check`
validates the reviewed inputs, builds the application JAR, and executes the
Java behavior tests.

The behavioral delta from the N70 baseline is summarized in
[`docs/BEHAVIORAL_DIFFERENCES.md`](../../docs/BEHAVIORAL_DIFFERENCES.md).
