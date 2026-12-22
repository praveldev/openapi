//! A field whose type has no schema.

use pravel_openapi::JsonSchema;

/// Has no schema.
struct Plain;

/// Holds one.
#[derive(JsonSchema)]
struct Holder {
    /// The field.
    field: Plain,
}

/// Does nothing.
fn main() {}
