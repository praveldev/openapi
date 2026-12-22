//! What the test files of this crate share: modules of hand-written controllers and checks of a document.

#![allow(dead_code)]

use std::{marker::PhantomData, sync::Arc};

use pravel::{App, AppError, AxumAdapter, Controller, Factory, Module, ModuleBuilder, Result};
use pravel_openapi::{DocumentBuilder, DocumentConfig, SwaggerModule};
use serde_json::Value;

/// A module with one controller.
pub struct Of<C>(PhantomData<fn() -> C>);

impl<C: Controller<Injectables = ()> + Default> Module for Of<C> {
    type Imports = ();

    /// Creates the module.
    async fn create((): ()) -> Result<Self> {
        Ok(Self(PhantomData))
    }

    /// Registers the controller.
    fn configure(self: &Arc<Self>, module: &mut ModuleBuilder) {
        module.controller(&Arc::new(C::default()), ());
    }
}

/// A module with two controllers.
pub struct Both<A, B>(PhantomData<fn() -> (A, B)>);

impl<A, B> Module for Both<A, B>
where
    A: Controller<Injectables = ()> + Default,
    B: Controller<Injectables = ()> + Default,
{
    type Imports = ();

    /// Creates the module.
    async fn create((): ()) -> Result<Self> {
        Ok(Self(PhantomData))
    }

    /// Registers the controllers.
    fn configure(self: &Arc<Self>, module: &mut ModuleBuilder) {
        module.controller(&Arc::new(A::default()), ());
        module.controller(&Arc::new(B::default()), ());
    }
}

/// Writes a controller without state from its path and builder calls.
#[macro_export]
macro_rules! controller {
    ($name:ident, $builder:expr) => {
        /// A hand-written controller of a test.
        #[derive(Default)]
        pub struct $name;

        impl pravel::Controller for $name {
            type Injectables = ();

            /// Declares the routes.
            fn routes((): ()) -> pravel::ControllerBuilder<Self> {
                $builder
            }
        }
    };
}

/// A configuration with the defaults.
pub fn config() -> DocumentConfig {
    DocumentBuilder::new().build()
}

/// Creates an application of `M`.
pub async fn app<M: Module>() -> App<M, AxumAdapter> {
    Factory::create::<M>().await.unwrap()
}

/// Initializes an application of `M` and returns its document, which is checked.
pub async fn document<M: Module>(config: DocumentConfig) -> Value {
    let mut app = app::<M>().await;
    app.init().await.unwrap();
    let document = SwaggerModule::create_document(&app, &config).unwrap();
    check(document.as_value());
    document.as_value().clone()
}

/// Returns the error that the document of `M` fails with.
pub async fn failure<M: Module>(config: DocumentConfig) -> String {
    let mut app = app::<M>().await;
    app.init().await.unwrap();
    let error: AppError = SwaggerModule::create_document(&app, &config).unwrap_err();
    error.to_string()
}

/// Checks that every reference of a document points to a schema of it, and that every schema is a JSON Schema
/// 2020-12.
pub fn check(document: &Value) {
    assert_eq!(document["openapi"], "3.1.0");
    walk(document, document);
}

/// Checks one value of a document and everything below it.
fn walk(document: &Value, value: &Value) {
    match value {
        Value::Object(object) => {
            if let Some(reference) = object.get("$ref").and_then(Value::as_str) {
                let pointer = reference.strip_prefix('#').unwrap();
                assert!(document.pointer(pointer).is_some(), "dangling {reference}");
            }
            if let Some(schema) = object.get("schema") {
                assert_schema(schema);
            }
            if std::ptr::eq(value, &document["components"])
                && let Some(schemas) = object.get("schemas").and_then(Value::as_object)
            {
                schemas.values().for_each(assert_schema);
            }
            object.values().for_each(|value| walk(document, value));
        }
        Value::Array(items) => items.iter().for_each(|item| walk(document, item)),
        _ => {}
    }
}

/// Checks a schema against the meta-schema of its draft.
fn assert_schema(schema: &Value) {
    assert!(
        jsonschema::draft202012::meta::is_valid(schema),
        "not a schema: {schema}"
    );
}
