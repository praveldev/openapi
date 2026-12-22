//! Trial 3 of section 8.3: a crate that depends on `pravel-openapi` and never names it, such as a library of
//! controllers next to the binary that calls `setup`. The compiler then does not load it.
//!
//! This file must not name the crate.

// `DetectDescription` is unused exactly because nothing is found; it is imported so that the probe could choose it.
#[allow(unused_imports)]
use pravel::__private::{DetectDescription as _, SkipDescription as _, TypeProbe};
use schemars::JsonSchema;

/// Has a schema, which nothing here can see.
#[derive(JsonSchema)]
struct Described;

/// The probe finds nothing, hence the advice of 5.2 to write `use pravel_openapi as _;`.
#[test]
fn a_crate_that_does_not_name_this_one_describes_nothing() {
    let found = (&TypeProbe::<Described>::new()).__pravel_described();
    assert!(found.is_none());
}
