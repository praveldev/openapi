---
name: pravel-openapi
description: "OpenAPI 3.1 and Swagger UI for pravel (Rust), the counterpart of @nestjs/swagger. Use for Swagger docs, SwaggerModule, DocumentBuilder, ApiProperty, ApiResponse, ApiTags, ApiBearerAuth, or exporting the API spec."
---

# pravel-openapi

## Install

**Use `#[dto]` with the feature `openapi` of `pravel-validation` for requests and answers, and `#[entity]` with that of `pravel-orm` for rows: then add neither `serde` nor `schemars`.** Only `#[derive(JsonSchema)]` of your own, as in the examples below, needs `schemars`.

```toml
pravel-openapi = "0.3.0"
schemars = "1"   # only for `#[derive(JsonSchema)]`
```

Or `pravel add pravel-openapi schemars`. Testing also needs `pravel-testing`.

| Feature | Default | Adds |
|---|---|---|
| `ui` | yes | Swagger UI embedded in the binary |

## Minimal example

```rust
use pravel::prelude::*;
use pravel_openapi::{DocumentBuilder, JsonSchema, SwaggerModule, api_response, api_tags};
use pravel_testing::{Test, request};

/// A new cat.
#[interface]
#[derive(JsonSchema)]
pub struct CreateCatDto {
    /// What it answers to.
    pub name: String,
}

/// Serves `/cats`.
#[controller("cats")]
#[apply(api_tags(["cats"]))]
impl CatsController {
    /// Adds a cat.
    #[post]
    #[apply(api_response(StatusCode::CONFLICT, "The name is taken"))]
    pub async fn create(dto: CreateCatDto) -> CreateCatDto {
        dto
    }
}

/// The application.
#[module(controllers = [CatsController])]
pub struct AppModule;

/// Serves the document and reads it.
#[pravel::main]
async fn main() -> Result<(), AppError> {
    let module = Test::create_testing_module::<AppModule>().compile().await?;
    let mut app = module.create_application();
    let config = DocumentBuilder::new().set_title("Cats").add_bearer_auth().build();
    SwaggerModule::setup("api", &mut app, config);
    app.init().await?;
    let answer = request(&app).get("/api-json").send().await.unwrap();
    let document: Value = answer.json().unwrap();
    assert_eq!(document["paths"]["/cats"]["post"]["summary"], "Adds a cat.");
    app.close().await
}
```

In a server: `Factory::create::<AppModule>()`, then `SwaggerModule::setup("api", &mut app, config)`, then `app.listen(3000)`. The page is at `/api`, the document at `/api-json`.

## Common tasks

`DocumentBuilder`: `set_title`, `set_description`, `set_version`, `add_server`, `add_tag(name, description)`, `add_bearer_auth`, `add_security(name, json)`, `add_security_requirements(name)`, `add_schema::<T>()`, `for_version`, `without_comments`, `build`.

Decorators, written `#[apply(..)]` on a controller or method:

| NestJS | pravel |
|---|---|
| `@ApiOperation` | the `///` of the handler; `api_operation(summary)`, `api_description`, `api_deprecated()`, `api_operation_id` |
| `@ApiResponse` | `api_response(status, text)`, `api_response_of::<T>(status, text)`, `api_response_content(status, text, media_type)` |
| `@ApiBody` | `api_body::<T>()` |
| `@ApiParam`, `@ApiQuery`, `@ApiHeader` | `api_param::<T>(name, text)`, `api_query::<T>`, `api_header::<T>` |
| `@ApiBearerAuth`, `@ApiSecurity` | `api_bearer_auth()`, `api_security(name)`, `api_no_security()` |
| `@ApiTags` | `api_tags(["cats"])` |
| `@ApiExcludeEndpoint` | `api_exclude()` |

- Document without serving: after `init`, `SwaggerModule::create_document(&app, &config)?`, then `to_json()` or `as_value()`.
- No page: `SwaggerModule::setup_with("api", &mut app, config, SwaggerOptions::new().ui(false))`.

Without macros, a route says its types:

```rust
use pravel::{RouteBuilder, prelude::*};
use pravel_openapi::{JsonSchema, schema_of};

/// A new cat.
#[interface]
#[derive(JsonSchema)]
struct CreateCatDto {
    name: String,
}

/// Builds `POST` with its description, types and text.
fn main() {
    let _route = RouteBuilder::post("")
        .params((body().to::<CreateCatDto>(),))
        .comment("Adds a cat.")
        .types([schema_of::<CreateCatDto>()]);
}
```

## Rules that are easy to get wrong

- Guards and the global prefix do not apply to the document routes: they are public. Leave `setup` out in production when the API is private.
- `api_bearer_auth` and the other security decorators only document; they protect nothing. The scheme must be declared (`add_bearer_auth` or `add_security`), else `init` fails.
- Every type of a parameter or response needs a schema, else `init` fails and lists them. Write `#[dto]` with the feature `openapi` of `pravel-validation` (`pravel add pravel-validation -F openapi`), which writes the rules into the document too, `#[entity]` with that of `pravel-orm` for a row, or `#[derive(JsonSchema)]` for a type with neither. Never two of them on one type. `#[interface]` alone gives no schema.
- Rules of `#[derive(Validate)]` without `#[dto]` are not in the document: use `#[dto]`, or repeat them for `schemars`, such as `#[schemars(length(min = 1))]`.
- Call `setup` before `init` or `listen`; after `init` it has no effect.
- A route with several versions that are not in the path needs `for_version`.
- A controller that is generic over a type needs `add_schema::<T>()`.
- WebSocket gateways, microservice messages and routes added by `map_router` are not in the document.

## Testing

Use `pravel-testing` as in the example: `init` catches a document that cannot be made, then assert on `/api-json`, or on `SwaggerModule::create_document(&app, &config)?.as_value()`.

## Do not

| NestJS habit | Write instead |
|---|---|
| `@ApiProperty()` on each field | `#[dto]`, its rules on the fields; `///` on fields |
| Swagger CLI plugin | nothing: types and handler comments are read |
| `SwaggerModule.setup('api', app, factory)` | `SwaggerModule::setup("api", &mut app, config)` |
| `@ApiResponse({ type: [Cat] })` | `api_response_of::<Vec<Cat>>(status, text)` |

Not supported: YAML, one document per module (`include`), `deepScanRoutes`, `customCss`, `swaggerOptions`, schemas generated from validation rules.
