//! Differential branch verification of the N70 dialogue pack.
//!
//! This crate carries no production code. Its integration test drives the
//! strict transliteration (the executable behavioral specification) and the
//! modern engine's live dialogue runtime side by side, comparing every
//! branch of every recovered conversation. It lives outside the modern
//! production crates because those manifests must never reference the
//! transliteration, even for tests; see
//! `tools/tests/test_modern_runtime_boundaries.py`.
