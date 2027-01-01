![Pravel OpenAPI: OpenAPI 3.1 documents and Swagger UI](https://raw.githubusercontent.com/praveldev/openapi/main/assets/banner.png)

# Pravel OpenAPI

[![CI](https://github.com/praveldev/openapi/actions/workflows/ci.yml/badge.svg)](https://github.com/praveldev/openapi/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)
[![Rust 1.100+](https://img.shields.io/badge/rust-1.100%2B-orange.svg)](Cargo.toml)

> **Status: in development and not ready for production.** `pravel-openapi` is an extension of [Pravel](https://github.com/praveldev/pravel), a Rust framework with the structure of NestJS. Its API may change before 1.0.

`pravel-openapi` is the counterpart of `@nestjs/swagger`: an OpenAPI 3.1 document of the application, and a Swagger UI page for it. Every Rust block on this page is a doctest. The page was tried by hand in Chromium.

**Declare what a route takes and answers with `#[dto]`** of [pravel-validation](https://github.com/praveldev/validation), with its feature `openapi`, or with `#[entity]` of [pravel-orm](https://github.com/praveldev/orm) and its feature `openapi`: the application then needs neither `serde` nor `schemars`. The examples below have neither crate and derive the schema themselves. That derive writes `schemars::` paths, so it needs `schemars = "1"` next to the crate:

```toml
pravel-openapi = "0.3.0"
schemars = "1"
```

## The document

NestJS:

```ts
export class CreateCatDto {
  @ApiProperty({ description: 'What it answers to' }) name: string;
}

@ApiTags('cats')
@Controller('cats')
export class CatsController {
  @Post() @ApiResponse({ status: 409, description: 'The name is taken' })
  create(@Body() dto: CreateCatDto): CreateCatDto {}
}

const config = new DocumentBuilder().setTitle('Cats').addBearerAuth().build();
SwaggerModule.setup('api', app, () => SwaggerModule.createDocument(app, config));
```

pravel:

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

Without macros, a route says the types that it uses:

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

`setup` serves the page at `/api` and the document at `/api-json`. `SwaggerModule::create_document(&app, &config)` returns it instead, after `init`, for a file or a test.

## Options

| NestJS | pravel |
|---|---|
| `setTitle`, `setDescription`, `setVersion`, `addServer`, `addTag` | `set_title`, `set_description`, `set_version`, `add_server`, `add_tag` |
| `addBearerAuth`, `addSecurity`, `addSecurityRequirements`, `extraModels` | `add_bearer_auth`, `add_security`, `add_security_requirements`, `add_schema::<T>()` |
| `@ApiOperation` | The `///` of the handler; `api_operation`, `api_description`, `api_deprecated`, `api_operation_id` |
| `@ApiResponse` | `api_response`, `api_response_of::<T>`, `api_response_content` |
| `@ApiBody`, `@ApiParam`, `@ApiQuery`, `@ApiHeader` | `api_body::<T>`, `api_param`, `api_query`, `api_header` |
| `@ApiBearerAuth`, `@ApiSecurity`, `@ApiTags` | `api_bearer_auth`, `api_security`, `api_no_security`, `api_tags` |
| `@ApiExcludeEndpoint`, `@ApiExcludeController` | `api_exclude` |
| `ui: false` | `SwaggerModule::setup_with(.., SwaggerOptions::new().ui(false))`, or `default-features = false` |

## Differences from NestJS

- The schema of a type comes from its definition, not from `@ApiProperty`: `#[dto]` with the feature `openapi` of `pravel-validation` writes it with the rules, `#[entity]` with that of `pravel-orm` for a row, and `#[derive(JsonSchema)]` for a type with neither. `#[interface]` alone gives no schema. **The rules of `#[derive(Validate)]` are not in the document**: write them for `schemars` too, such as `#[schemars(length(min = 1))]`.
- The types of the parameters and of the answer are found by themselves. A document that would be wrong is not made: `init` fails when a type has no schema, unless `api_body`, `api_response_of` or `api_exclude` says what to do.
- Guards and the global prefix do not apply to the routes of the document. Leave `setup` out in production when the API is private.
- Messages of microservices and gateways are not in the document, nor what `map_router` adds.
- The comments of handlers are read without a compiler plugin; `without_comments` leaves them out.

## Not supported yet

YAML, one document for each module (`include`), `deepScanRoutes`, the other options of `SwaggerCustomOptions` (`customCss`, `swaggerOptions` and so on), and a generator of schemas from validation rules.

## For AI assistants

[skills/pravel-openapi](skills/pravel-openapi/SKILL.md) is an agent skill: one file with what an assistant needs to use this crate. Copy the folder to `.claude/skills/` of your project, or to the place where your tool looks for skills. Its Rust blocks run as tests. [AGENTS.md](AGENTS.md) is for assistants that work on this repository.

## Contributing

Issues and pull requests are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md) and the [code of conduct](CODE_OF_CONDUCT.md). Report a vulnerability in private, as [SECURITY.md](SECURITY.md) describes. What changed is in the [changelog](CHANGELOG.md).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.

The files in `assets` are from [Swagger UI](https://github.com/swagger-api/swagger-ui), under the Apache License, Version 2.0: see [`assets/LICENSE`](https://raw.githubusercontent.com/praveldev/openapi/main/assets/LICENSE) and [`assets/NOTICE`](https://raw.githubusercontent.com/praveldev/openapi/main/assets/NOTICE).

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in `pravel-openapi` by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
