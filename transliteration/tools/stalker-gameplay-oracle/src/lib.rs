//! Differential gameplay oracle between the modern engine and the strict
//! transliteration.
//!
//! The crate body is empty on purpose: everything lives in the integration
//! test, which links the modern `stalker-engine` as the candidate and drives
//! the transliteration's own headless session (`stalker-linux`) as the
//! reference — the same full boot, menu, and frame path a player exercises.
