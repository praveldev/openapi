//! T-OA-21 and the trials of section 8.3: what `#[controller]` finds about a type.

// Clippy allows these in test functions only, not in the helpers around them.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::marker::PhantomData;

use pravel::__private::{
    DetectDescription as _, PlainReturnType as _, ReturnProbe, SkipDescription as _, TypeProbe,
};
use pravel::{Result, TypeRef};
use pravel_openapi::JsonSchema;

/// Has a schema.
#[derive(JsonSchema)]
struct Described;

/// Has none.
struct Plain;

/// An alias of a `Result`.
type Answer = Result<Described>;

/// Returns the type that a probe finds.
macro_rules! found {
    ($probe:expr) => {
        (&$probe).__pravel_described().map(|found| found.ty())
    };
}

/// A type with a schema is found, one without is not.
#[test]
fn a_probe_finds_only_types_with_a_schema() {
    assert_eq!(
        found!(TypeProbe::<Described>::new()),
        Some(TypeRef::of::<Described>())
    );
    assert_eq!(found!(TypeProbe::<Plain>::new()), None);
}

/// The type inside a `Result`, also an alias, is the one described.
#[test]
fn a_return_type_is_described_without_its_result() {
    let described = Some(TypeRef::of::<Described>());
    let returned = ReturnProbe::<Result<Described>>::new().__pravel_value();
    assert_eq!(found!(returned), described);
    let returned = ReturnProbe::<std::result::Result<Described, String>>::new().__pravel_value();
    assert_eq!(found!(returned), described);
    let returned = ReturnProbe::<Answer>::new().__pravel_value();
    assert_eq!(found!(returned), described);
    let returned = ReturnProbe::<Described>::new().__pravel_value();
    assert_eq!(found!(returned), described);
    let returned = ReturnProbe::<Result<Plain>>::new().__pravel_value();
    assert_eq!(found!(returned), None);
}

/// Stands for a controller that is generic over a type.
struct Generic<T>(PhantomData<T>);

impl<T: 'static> Generic<T> {
    /// Probes `T` without knowing that it has a schema.
    fn unbounded() -> Option<TypeRef> {
        found!(TypeProbe::<T>::new())
    }
}

/// The same, with the bound.
struct Bounded<T>(PhantomData<T>);

impl<T: JsonSchema + 'static> Bounded<T> {
    /// Probes `T` knowing that it has a schema.
    fn found() -> Option<TypeRef> {
        found!(TypeProbe::<T>::new())
    }
}

/// Trial 4: a generic controller finds a schema only with the bound, hence `add_schema`.
#[test]
fn a_generic_type_needs_the_bound() {
    assert_eq!(Generic::<Described>::unbounded(), None);
    assert_eq!(
        Bounded::<Described>::found(),
        Some(TypeRef::of::<Described>())
    );
}
