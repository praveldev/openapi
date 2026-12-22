//! OpenAPI documents and Swagger UI for pravel, the counterpart of @nestjs/swagger.
//!
//! [`SwaggerModule::setup`] serves the OpenAPI 3.1 document of an application and, with the feature `ui` (on by
//! default), a page for it. The types of the handlers come from `#[derive(JsonSchema)]`, the rest from
//! [`DocumentBuilder`] and from the `api_*` decorators. A document that would be wrong is not made: `init` fails.
//!
//! An application also needs `schemars = "1"` in its `Cargo.toml`, because the derive writes `schemars::` paths.

use std::any::Any;

use pravel::{
    App, AppError, AxumAdapter, DescribedBy, HttpAdapter, Module, TypeDescription, Typed,
};
use serde_json::Value;

mod builder;
mod decorators;
mod document;
#[cfg(feature = "ui")]
mod page;
mod schemas;
mod serve;

pub use builder::{DocumentBuilder, DocumentConfig};
pub use decorators::{
    api_bearer_auth, api_body, api_deprecated, api_description, api_exclude, api_header,
    api_no_security, api_operation, api_operation_id, api_param, api_query, api_response,
    api_response_content, api_response_of, api_security, api_tags,
};
pub use schemars::{self, JsonSchema};

/// Names this crate in `DescribedBy`. It has no values.
pub enum OpenApi {}

impl<T: JsonSchema + 'static> DescribedBy<OpenApi> for Typed<T> {
    /// Gives a document the way to write the schema of `T` (the metadata that `@ApiProperty` leaves in NestJS).
    fn describe(target: &mut dyn Any) {
        schemas::record::<T>(target);
    }
}

/// Returns the description of `T` for `RouteBuilder::types`: the macro-free form of what `#[controller]` finds by
/// itself (`design:paramtypes` in NestJS).
pub fn schema_of<T: JsonSchema + 'static>() -> TypeDescription {
    TypeDescription::new::<T>(<Typed<T> as DescribedBy<OpenApi>>::describe)
}

/// Serves and creates documents (`SwaggerModule`).
pub struct SwaggerModule;

impl SwaggerModule {
    /// Serves the page at `path` and the document at `<path>-json` (`SwaggerModule.setup`). Call it before `listen`.
    /// The document is made by `init`, which fails when it cannot be correct. Guards and the global prefix do not
    /// apply to these routes. Has no effect after `init`.
    pub fn setup<M: Module>(path: &str, app: &mut App<M, AxumAdapter>, config: DocumentConfig) {
        Self::setup_with(path, app, config, SwaggerOptions::new());
    }

    /// Same as [`SwaggerModule::setup`], with options (the fourth argument of `SwaggerModule.setup`).
    pub fn setup_with<M: Module>(
        path: &str,
        app: &mut App<M, AxumAdapter>,
        config: DocumentConfig,
        options: SwaggerOptions,
    ) {
        serve::setup(path, app, config, options);
    }

    /// Creates the document of an initialized application (`SwaggerModule.createDocument`), for a file or a test.
    /// Fails with `NotInitialized` before `init`, and like `init` when the document cannot be correct.
    pub fn create_document<M: Module, A: HttpAdapter>(
        app: &App<M, A>,
        config: &DocumentConfig,
    ) -> Result<OpenApiDocument, AppError> {
        let value = document::build(app.routes()?, config)?;
        Ok(OpenApiDocument { value })
    }
}

/// What `setup` serves (`SwaggerCustomOptions`). By default the document, and the page with the feature `ui`.
#[derive(Clone, Debug)]
pub struct SwaggerOptions {
    /// Read only with the feature `ui`, without which there is no page to serve.
    #[cfg_attr(not(feature = "ui"), allow(dead_code))]
    ui: bool,
}

impl Default for SwaggerOptions {
    /// Same as [`SwaggerOptions::new`] (the defaults of `SwaggerCustomOptions`).
    fn default() -> Self {
        Self::new()
    }
}

impl SwaggerOptions {
    /// Creates the default options (an empty `SwaggerCustomOptions`).
    pub fn new() -> Self {
        Self { ui: true }
    }

    /// Serves the page or not (`ui`).
    pub fn ui(self, enabled: bool) -> Self {
        Self { ui: enabled }
    }
}

/// A finished document (`OpenAPIObject`). Keys are in alphabetical order, so two runs give the same text.
#[derive(Clone, Debug)]
pub struct OpenApiDocument {
    value: Value,
}

impl OpenApiDocument {
    /// Returns the document as JSON (the object that `createDocument` returns).
    pub fn as_value(&self) -> &Value {
        &self.value
    }

    /// Returns the document as indented JSON text (`JSON.stringify(document, null, 2)`).
    pub fn to_json(&self) -> String {
        format!("{:#}", self.value)
    }
}

/// Compiles the Rust blocks of the README as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

/// Compiles the Rust blocks of the agent skill as doctests.
#[cfg(doctest)]
#[doc = include_str!("../skills/pravel-openapi/SKILL.md")]
pub struct SkillDoctests;
