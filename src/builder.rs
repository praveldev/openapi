//! The description of an API that the routes do not give (`DocumentBuilder`).

use std::{any::TypeId, collections::BTreeMap};

use schemars::JsonSchema;
use serde_json::{Value, json};

use crate::schemas::{SchemaFn, schema_fn};

/// What `DocumentBuilder::build` returns (the result of `DocumentBuilder.build()` in NestJS).
#[derive(Clone)]
pub struct DocumentConfig(pub(crate) Settings);

/// Everything the builder collects.
#[derive(Clone)]
pub(crate) struct Settings {
    pub(crate) title: String,
    pub(crate) version: String,
    pub(crate) description: Option<String>,
    pub(crate) servers: Vec<String>,
    pub(crate) tags: Vec<(String, String)>,
    pub(crate) schemes: BTreeMap<String, Value>,
    pub(crate) requirements: Vec<String>,
    pub(crate) schemas: Vec<(TypeId, SchemaFn)>,
    pub(crate) for_version: Option<String>,
    pub(crate) version_header: Option<String>,
    pub(crate) comments: bool,
}

/// Describes the API (`DocumentBuilder`).
pub struct DocumentBuilder(Settings);

impl Default for DocumentBuilder {
    /// Same as [`DocumentBuilder::new`] (`new DocumentBuilder()`).
    fn default() -> Self {
        Self::new()
    }
}

impl DocumentBuilder {
    /// Starts a description with the title `API` and the version `1.0` (`new DocumentBuilder()`).
    pub fn new() -> Self {
        Self(Settings {
            title: "API".to_owned(),
            version: "1.0".to_owned(),
            description: None,
            servers: Vec::new(),
            tags: Vec::new(),
            schemes: BTreeMap::new(),
            requirements: Vec::new(),
            schemas: Vec::new(),
            for_version: None,
            version_header: None,
            comments: true,
        })
    }

    /// Sets the title (`setTitle`).
    pub fn set_title(mut self, title: &str) -> Self {
        self.0.title = title.to_owned();
        self
    }

    /// Sets the description, as Markdown (`setDescription`).
    pub fn set_description(mut self, text: &str) -> Self {
        self.0.description = Some(text.to_owned());
        self
    }

    /// Sets the version of the API, not of OpenAPI (`setVersion`).
    pub fn set_version(mut self, version: &str) -> Self {
        self.0.version = version.to_owned();
        self
    }

    /// Adds the URL of a server (`addServer`). The page may then send requests to it.
    pub fn add_server(mut self, url: &str) -> Self {
        self.0.servers.push(url.to_owned());
        self
    }

    /// Describes a tag (`addTag`).
    pub fn add_tag(mut self, name: &str, description: &str) -> Self {
        self.0.tags.push((name.to_owned(), description.to_owned()));
        self
    }

    /// Declares the scheme `bearer`, a JWT in `Authorization` (`addBearerAuth`).
    pub fn add_bearer_auth(self) -> Self {
        let scheme = json!({ "type": "http", "scheme": "bearer", "bearerFormat": "JWT" });
        self.add_security("bearer", scheme)
    }

    /// Declares a scheme as the JSON of a Security Scheme Object (`addSecurity`).
    pub fn add_security(mut self, name: &str, scheme: Value) -> Self {
        self.0.schemes.insert(name.to_owned(), scheme);
        self
    }

    /// Requires a scheme on every route (`addSecurityRequirements`), for an application with a global guard.
    pub fn add_security_requirements(mut self, name: &str) -> Self {
        self.0.requirements.push(name.to_owned());
        self
    }

    /// Makes a type known to every route (`extraModels`), for a controller that is generic over it.
    pub fn add_schema<T: JsonSchema + 'static>(mut self) -> Self {
        self.0.schemas.push((TypeId::of::<T>(), schema_fn::<T>()));
        self
    }

    /// Documents this version where the version is not in the path (the `version` of a NestJS document per version).
    pub fn for_version(mut self, version: &str) -> Self {
        self.0.for_version = Some(version.to_owned());
        self.0.version_header = None;
        self
    }

    /// Same, and lists `header` as a parameter of the versioned routes. NestJS has no counterpart.
    pub fn for_version_header(mut self, header: &str, version: &str) -> Self {
        self.0.for_version = Some(version.to_owned());
        self.0.version_header = Some(header.to_owned());
        self
    }

    /// Leaves the `///` of handlers out. Those of DTOs are the business of `schemars`. NestJS has no counterpart: the
    /// comments are read by its compiler plugin only.
    pub fn without_comments(mut self) -> Self {
        self.0.comments = false;
        self
    }

    /// Finishes the description (`build`).
    pub fn build(self) -> DocumentConfig {
        DocumentConfig(self.0)
    }
}
