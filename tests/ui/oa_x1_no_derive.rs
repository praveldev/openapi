//! A type without the derive cannot be named where a schema is asked for.

use pravel_openapi::{api_body, schema_of};

/// Has no schema.
struct Plain;

/// Names it twice.
fn main() {
    let _ = schema_of::<Plain>();
    let _ = api_body::<Plain>();
}
