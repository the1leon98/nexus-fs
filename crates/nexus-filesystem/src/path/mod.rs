//! Path types and syntactic validation (SECURITY.md 4.1, DATABASE.md 4).
//!
//! Nothing in this module touches the disk. A valid [`NormalizedPath`] says nothing about links:
//! whether a file really lies inside a storage root is decided on open handles (SECURITY.md 4.2).

mod key;
mod natural;
mod normalize;
mod validate;

pub use key::PathKey;
pub use natural::{natural_cmp, natural_sort_key};
pub use normalize::NormalizedPath;
pub use validate::validate_new_name;
