//! The decorators that say what the types of a handler cannot.

use pravel::{Decorators, MetadataKey, StatusCode};
use schemars::JsonSchema;

use crate::schemas::{SchemaFn, schema_fn};

/// Key of the list of everything these decorators add to a controller or a route.
pub(crate) static ENTRIES: MetadataKey<Vec<Entry>> = MetadataKey::new("pravel_openapi:entries");

/// What one decorator says.
pub(crate) enum Entry {
    Summary(String),
    Description(String),
    Deprecated,
    OperationId(String),
    Tags(Vec<String>),
    Response {
        status: StatusCode,
        description: String,
        content: Content,
    },
    Body(SchemaFn),
    Param {
        place: &'static str,
        name: String,
        description: String,
        schema: SchemaFn,
    },
    Security(String),
    NoSecurity,
    Exclude,
}

/// The body of a declared response.
pub(crate) enum Content {
    /// The entry says nothing about the body.
    Unsaid,
    /// The body is a value of a type, `None` for `()`.
    Schema(Option<SchemaFn>),
    /// The body is bytes of a media type.
    Media(String),
}

/// Makes a set of decorators with one entry.
fn entry(entry: Entry) -> Decorators {
    Decorators::new().push_metadata(&ENTRIES, entry)
}

/// Sets the summary of an operation (`@ApiOperation({ summary })`).
pub fn api_operation(summary: &str) -> Decorators {
    entry(Entry::Summary(summary.to_owned()))
}

/// Sets the description of an operation (`@ApiOperation({ description })`).
pub fn api_description(text: &str) -> Decorators {
    entry(Entry::Description(text.to_owned()))
}

/// Marks an operation as deprecated (`@ApiOperation({ deprecated: true })`).
pub fn api_deprecated() -> Decorators {
    entry(Entry::Deprecated)
}

/// Replaces the generated operation id (`@ApiOperation({ operationId })`).
pub fn api_operation_id(id: &str) -> Decorators {
    entry(Entry::OperationId(id.to_owned()))
}

/// Puts operations under tags (`@ApiTags`).
pub fn api_tags<const N: usize>(tags: [&str; N]) -> Decorators {
    entry(Entry::Tags(tags.map(str::to_owned).to_vec()))
}

/// Builds the entry of a declared response.
fn response(status: StatusCode, description: &str, content: Content) -> Decorators {
    entry(Entry::Response {
        status,
        description: description.to_owned(),
        content,
    })
}

/// Declares a response without saying what its body is (`@ApiResponse`).
pub fn api_response(status: StatusCode, description: &str) -> Decorators {
    response(status, description, Content::Unsaid)
}

/// Declares a response whose body is a `T` (`@ApiResponse({ type: T })`).
pub fn api_response_of<T: JsonSchema + 'static>(
    status: StatusCode,
    description: &str,
) -> Decorators {
    let schema = (std::any::TypeId::of::<T>() != std::any::TypeId::of::<()>()).then(schema_fn::<T>);
    response(status, description, Content::Schema(schema))
}

/// Declares a response of a media type, for a file or a stream (`@ApiProduces`).
pub fn api_response_content(status: StatusCode, description: &str, media_type: &str) -> Decorators {
    response(status, description, Content::Media(media_type.to_owned()))
}

/// Declares the type of the request body (`@ApiBody({ type: T })`).
pub fn api_body<T: JsonSchema + 'static>() -> Decorators {
    entry(Entry::Body(schema_fn::<T>()))
}

/// Builds the entry of a declared parameter.
fn parameter<T: JsonSchema + 'static>(
    place: &'static str,
    name: &str,
    description: &str,
) -> Decorators {
    entry(Entry::Param {
        place,
        name: name.to_owned(),
        description: description.to_owned(),
        schema: schema_fn::<T>(),
    })
}

/// Describes a path parameter (`@ApiParam`). `init` fails when the path of the route does not have it.
pub fn api_param<T: JsonSchema + 'static>(name: &str, description: &str) -> Decorators {
    parameter::<T>("path", name, description)
}

/// Describes a query parameter (`@ApiQuery`).
pub fn api_query<T: JsonSchema + 'static>(name: &str, description: &str) -> Decorators {
    parameter::<T>("query", name, description)
}

/// Describes a request header (`@ApiHeader`).
pub fn api_header<T: JsonSchema + 'static>(name: &str, description: &str) -> Decorators {
    parameter::<T>("header", name, description)
}

/// Requires the scheme `bearer` (`@ApiBearerAuth`).
pub fn api_bearer_auth() -> Decorators {
    api_security("bearer")
}

/// Requires a declared security scheme (`@ApiSecurity`). Several of them are alternatives, as in NestJS.
pub fn api_security(name: &str) -> Decorators {
    entry(Entry::Security(name.to_owned()))
}

/// Requires nothing, as an exception to `add_security_requirements`. NestJS has no counterpart.
pub fn api_no_security() -> Decorators {
    entry(Entry::NoSecurity)
}

/// Leaves a route or a controller out of the document (`@ApiExcludeEndpoint`, `@ApiExcludeController`).
pub fn api_exclude() -> Decorators {
    entry(Entry::Exclude)
}
