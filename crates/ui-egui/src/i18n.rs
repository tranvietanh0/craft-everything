//! UI localisation. The catalogs and the lookup live in `craft-anything-i18n`, which the Discord
//! bot shares; this module re-exports it so the interface calls `i18n::tr` as before.

pub use craft_anything_i18n::*;
