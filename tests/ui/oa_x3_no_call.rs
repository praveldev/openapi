//! A decorator named without calling it.

use pravel::{ControllerBuilder, Decorators};
use pravel_openapi::api_tags;

/// A controller.
struct Controller;

/// Applies the function itself.
fn main() {
    let tags: Decorators = api_tags::<1>;
    let _: Option<ControllerBuilder<Controller>> = None;
}
