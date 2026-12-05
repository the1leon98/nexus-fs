//! Protocol version information.
//!
//! NEXUS uses `MAJOR.MINOR` versioning. A MINOR change only adds methods or optional fields;
//! a MAJOR change breaks the wire format (API.md 3).

/// Current NEXUS protocol version as `(major, minor)`.
pub const PROTOCOL_VERSION: (u16, u16) = (1, 0);

/// Current NEXUS protocol version in `"MAJOR.MINOR"` form.
pub const PROTOCOL_VERSION_STRING: &str = "1.0";

/// Returns the current protocol version as a `"MAJOR.MINOR"` string.
#[must_use]
pub fn protocol_version_string() -> String {
    format!("{}.{}", PROTOCOL_VERSION.0, PROTOCOL_VERSION.1)
}
