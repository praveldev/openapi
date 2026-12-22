//! Types: which schema a parameter, a body and a response get, and what fails without one.

// Clippy allows these in test functions only, not in the helpers around them.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
// What these types are for is their shape; no value of most of them is ever made.
#![allow(dead_code)]

mod common;

use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use common::{Of, config, document, failure};
use pravel::{
    ControllerBuilder, DefaultValuePipe, Module, ModuleBuilder, OnModuleInit, ParseArrayPipe,
    ParseIntPipe, Reply, Result, RouteBuilder, StatusCode, StreamableFile, Value, body, body_field,
    custom, header, param, query, query_all,
};
use pravel_openapi::{
    DocumentBuilder, JsonSchema, SwaggerModule, api_body, api_header, api_param, api_query,
    api_response, api_response_content, api_response_of, schema_of,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// Has no schema.
#[derive(Deserialize, Serialize)]
pub struct Bare;

/// What a client sends.
#[derive(Deserialize, JsonSchema)]
pub struct CreateOrder {
    /// Two capital letters.
    pub country: String,
    /// A note.
    pub note: Option<String>,
}

/// Reads a `Bare` value.
async fn read_bare<C>(_controller: Arc<C>, _id: Bare, _body: Bare) -> Result<Bare> {
    Ok(Bare)
}

controller!(
    MissingController,
    ControllerBuilder::new("orders").route(
        RouteBuilder::post(":id")
            .name("create")
            .params((param("id").to::<Bare>(), body().to::<Bare>()))
            .handler(read_bare)
    )
);

/// Set when a lifecycle hook ran.
static HOOKED: AtomicBool = AtomicBool::new(false);

/// A provider with a hook.
struct Watcher;

impl OnModuleInit for Watcher {
    /// Records that hooks ran.
    async fn on_module_init(&self) -> Result<()> {
        HOOKED.store(true, Ordering::SeqCst);
        Ok(())
    }
}

/// The controller without schemas next to a provider with a hook.
struct Hooked;

impl Module for Hooked {
    type Imports = ();

    /// Creates the module.
    async fn create((): ()) -> Result<Self> {
        Ok(Self)
    }

    /// Registers the controller and the hook.
    fn configure(self: &Arc<Self>, module: &mut ModuleBuilder) {
        module.controller(&Arc::new(MissingController), ());
        module.on_module_init(&Arc::new(Watcher));
    }
}

/// OA-9: `init` fails before any hook and lists every type without a schema.
#[tokio::test]
async fn init_lists_every_type_without_a_schema() {
    let mut app = common::app::<Hooked>().await;
    SwaggerModule::setup("api", &mut app, config());
    let error = app.init().await.unwrap_err().to_string();
    let bare = std::any::type_name::<Bare>();
    let expected = format!(
        "openapi: 3 types have no schema:\n  `{bare}`, the path parameter `id` of `MissingController::create` \
         (POST /orders/:id)\n  `{bare}`, the body of `MissingController::create` (POST /orders/:id)\n  \
         `{bare}`, the answer of `MissingController::create` (POST /orders/:id)\n"
    );
    assert!(error.starts_with(&expected), "{error}");
    assert!(error.contains("write `use pravel_openapi as _;`"));
    assert!(!HOOKED.load(Ordering::SeqCst));
}

/// Streams a file.
async fn file<C>(_controller: Arc<C>) -> Result<StreamableFile> {
    Ok(StreamableFile::new("x"))
}

/// Answers with a reply.
async fn reply<C>(_controller: Arc<C>) -> Result<Reply> {
    Ok(Reply::empty())
}

/// Answers with a value without a schema.
async fn bare<C>(_controller: Arc<C>) -> Result<Bare> {
    Ok(Bare)
}

controller!(
    ExceptionsController,
    ControllerBuilder::new("e")
        .route(RouteBuilder::get("file").name("file").handler(file))
        .route(
            RouteBuilder::get("declared")
                .name("declared")
                .apply(api_response_of::<String>(StatusCode::OK, "Text"))
                .handler(reply)
        )
        .route(
            RouteBuilder::get("accepted")
                .name("accepted")
                .apply(api_response(StatusCode::ACCEPTED, "Later"))
                .handler(bare)
        )
        .route(
            RouteBuilder::delete("gone")
                .name("gone")
                .http_code(StatusCode::NO_CONTENT)
                .handler(reply)
        )
        .route(
            RouteBuilder::get("csv")
                .name("csv")
                .apply(api_response_content(StatusCode::OK, "Sheet", "text/csv"))
                .handler(reply)
        )
);
controller!(
    UndeclaredController,
    ControllerBuilder::new("u").route(
        RouteBuilder::get("")
            .name("answer")
            .apply(api_response(StatusCode::NOT_FOUND, "Gone"))
            .handler(reply)
    )
);

/// OA-9: a file, a declared response and a status without a body need no schema; an error response replaces nothing.
#[tokio::test]
async fn some_places_need_no_schema() {
    let document = document::<Of<ExceptionsController>>(config()).await;
    let response = |path: &str, method: &str, status: &str| {
        document["paths"][path][method]["responses"][status].clone()
    };
    assert_eq!(
        response("/e/file", "get", "200"),
        json!({ "description": "OK", "content": { "application/octet-stream": {} } })
    );
    assert_eq!(
        response("/e/declared", "get", "200"),
        json!({ "description": "Text", "content": { "text/html": { "schema": { "type": "string" } } } })
    );
    assert_eq!(
        response("/e/accepted", "get", "200"),
        json!({ "description": "OK" })
    );
    assert_eq!(
        response("/e/accepted", "get", "202"),
        json!({ "description": "Later" })
    );
    assert_eq!(
        response("/e/gone", "delete", "204"),
        json!({ "description": "No Content" })
    );
    assert_eq!(
        response("/e/csv", "get", "200"),
        json!({ "description": "Sheet", "content": { "text/csv": {} } })
    );
    let error = failure::<Of<UndeclaredController>>(config()).await;
    assert!(
        error.starts_with("openapi: 1 type has no schema:\n"),
        "{error}"
    );
}

/// Described by `add_schema` only.
#[derive(Serialize, JsonSchema)]
pub struct Extra {
    /// A number.
    pub count: u8,
}

/// Answers with an `Extra`.
async fn extra<C>(_controller: Arc<C>) -> Result<Extra> {
    Ok(Extra { count: 1 })
}

/// Answers with a number.
async fn number<C>(_controller: Arc<C>) -> Result<i64> {
    Ok(1)
}

controller!(
    AddedController,
    ControllerBuilder::new("a")
        .route(RouteBuilder::get("").name("extra").handler(extra))
        .route(RouteBuilder::get("number").name("number").handler(number))
);

/// OA-7: `add_schema` and the built-in table describe types that a route does not.
#[tokio::test]
async fn schemas_are_looked_up_beyond_the_route() {
    assert!(
        failure::<Of<AddedController>>(config())
            .await
            .contains("Extra")
    );
    let config = DocumentBuilder::new().add_schema::<Extra>().build();
    let document = document::<Of<AddedController>>(config).await;
    assert!(document["components"]["schemas"]["Extra"].is_object());
    assert_eq!(
        document["paths"]["/a/number"]["get"]["responses"]["200"]["content"],
        json!({ "text/html": { "schema": { "type": "integer", "format": "int64" } } })
    );
}

/// Read and written differently.
#[derive(Serialize, Deserialize, JsonSchema)]
pub struct Account {
    /// The name.
    pub name: String,
    /// Read, never written.
    #[serde(skip_serializing)]
    pub password: String,
}

/// Holds an account: its own text is the same in both directions.
#[derive(Serialize, Deserialize, JsonSchema)]
pub struct Team {
    /// Its owner.
    pub owner: Account,
}

/// Takes and returns a team.
async fn save<C>(_controller: Arc<C>, team: Team) -> Result<Team> {
    Ok(team)
}

controller!(
    TeamController,
    ControllerBuilder::new("teams").route(
        RouteBuilder::put("")
            .name("save")
            .params((body().to::<Team>(),))
            .types([schema_of::<Team>()])
            .handler(save)
    )
);

/// OA-8: a schema that differs when written is renamed, and so is every response schema that refers to it.
#[tokio::test]
async fn contracts_that_differ_give_two_schemas() {
    let document = document::<Of<TeamController>>(config()).await;
    let schemas = &document["components"]["schemas"];
    let names: Vec<&String> = schemas.as_object().unwrap().keys().collect();
    assert_eq!(
        names,
        ["Account", "AccountResponse", "Team", "TeamResponse"]
    );
    assert!(schemas["Account"]["properties"]["password"].is_object());
    assert!(
        schemas["AccountResponse"]["properties"]
            .get("password")
            .is_none()
    );
    assert_eq!(
        schemas["TeamResponse"]["properties"]["owner"]["$ref"],
        "#/components/schemas/AccountResponse"
    );
    let put = &document["paths"]["/teams"]["put"];
    let schema = |value: &Value| value["content"]["application/json"]["schema"]["$ref"].clone();
    assert_eq!(schema(&put["requestBody"]), "#/components/schemas/Team");
    assert_eq!(
        schema(&put["responses"]["200"]),
        "#/components/schemas/TeamResponse"
    );
}

/// First type called `Item`.
mod first {
    use super::{JsonSchema, Serialize};

    /// An item.
    #[derive(Serialize, JsonSchema)]
    pub struct Item {
        /// A number.
        pub a: u8,
    }
}

/// Second type called `Item`.
mod second {
    use super::{JsonSchema, Serialize};

    /// Another item.
    #[derive(Serialize, JsonSchema)]
    pub struct Item {
        /// A text.
        pub b: String,
    }
}

/// A generic type.
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "Paged{T}")]
pub struct Paged<T> {
    /// The values.
    pub items: Vec<T>,
}

/// A recursive type.
#[derive(Serialize, JsonSchema)]
pub struct Node {
    /// Below it.
    pub children: Vec<Node>,
}

/// The types of one answer of each kind.
#[derive(Serialize, JsonSchema)]
pub struct Everything {
    /// One.
    pub first: first::Item,
    /// Two.
    pub second: second::Item,
    /// Three.
    pub paged_first: Paged<first::Item>,
    /// Four.
    pub paged_text: Paged<String>,
    /// Five.
    pub node: Node,
}

/// Answers with everything.
async fn everything<C>(_controller: Arc<C>) -> Result<Option<Everything>> {
    Ok(None)
}

controller!(
    NamesController,
    ControllerBuilder::new("n").route(
        RouteBuilder::get("")
            .name("all")
            .types([schema_of::<Option<Everything>>()])
            .handler(everything)
    )
);

/// OA-10, OA-15: names are told apart, generic and recursive types work, and `null` leaves an optional answer.
#[tokio::test]
async fn names_and_recursion() {
    let document = document::<Of<NamesController>>(config()).await;
    let schemas = document["components"]["schemas"].as_object().unwrap();
    let names: Vec<&str> = schemas.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            "Everything",
            "Item",
            "Item2",
            "Node",
            "PagedItem",
            "Pagedstring"
        ]
    );
    assert_eq!(
        document["paths"]["/n"]["get"]["responses"]["200"],
        json!({
            "description": "OK. The body can be empty.",
            "content": { "application/json": { "schema": { "$ref": "#/components/schemas/Everything" } } }
        })
    );
}

/// A whole query.
#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    /// Words to look for.
    pub search_text: String,
    /// How many.
    #[serde(default)]
    pub page_size: u8,
    /// Where.
    pub country: Option<String>,
}

/// One of two queries.
#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Either {
    /// By number.
    Id {
        /// The number.
        id: u8,
    },
    /// By name.
    Name {
        /// The name.
        name: String,
    },
}

/// Reads five arguments.
async fn list<C>(
    _controller: Arc<C>,
    _page: i64,
    _ids: Value,
    _sort: Option<String>,
    _trace: Value,
    _auth: Value,
) -> Result<()> {
    Ok(())
}

/// Reads the whole query as a struct.
async fn filtered<C>(_controller: Arc<C>, _filter: Filter) -> Result<()> {
    Ok(())
}

/// Reads the whole query as a map.
async fn mapped<C>(_controller: Arc<C>, _map: HashMap<String, String>) -> Result<()> {
    Ok(())
}

/// Reads the whole query as one of two shapes.
async fn either<C>(_controller: Arc<C>, _either: Either) -> Result<()> {
    Ok(())
}

controller!(
    QueryController,
    ControllerBuilder::new("q")
        .route(
            RouteBuilder::get(":shop")
                .name("list")
                .params((
                    query("page")
                        .pipe(DefaultValuePipe::new(1))
                        .pipe(ParseIntPipe),
                    query("ids").pipe(ParseArrayPipe::new().optional()),
                    query("sort").to::<Option<String>>(),
                    header("x-trace"),
                    header("Authorization"),
                ))
                .types([schema_of::<Option<String>>()])
                .handler(list)
        )
        .route(
            RouteBuilder::get("filter")
                .name("filtered")
                .params((query_all().to::<Filter>(),))
                .types([schema_of::<Filter>()])
                .handler(filtered)
        )
        .route(
            RouteBuilder::get("map")
                .name("mapped")
                .params((query_all().to::<HashMap<String, String>>(),))
                .types([schema_of::<HashMap<String, String>>()])
                .handler(mapped)
        )
        .route(
            RouteBuilder::get("either")
                .name("either")
                .params((query_all().to::<Either>(),))
                .types([schema_of::<Either>()])
                .handler(either)
        )
);

/// Returns the parameter of a list with this name.
fn named<'a>(parameters: &'a Value, name: &str) -> &'a Value {
    let found = parameters
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name);
    found.unwrap_or(&Value::Null)
}

/// OA-11: what is required, what has no `null`, the unread path parameter and the ignored headers.
#[tokio::test]
async fn named_parameters() {
    let document = document::<Of<QueryController>>(config()).await;
    let parameters = &document["paths"]["/q/{shop}"]["get"]["parameters"];
    assert_eq!(parameters.as_array().unwrap().len(), 5);
    assert_eq!(
        named(parameters, "shop"),
        &json!({ "name": "shop", "in": "path", "required": true, "schema": { "type": "string" } })
    );
    assert!(named(parameters, "page").get("required").is_none());
    assert!(named(parameters, "ids").get("required").is_none());
    assert!(named(parameters, "sort").get("required").is_none());
    assert_eq!(
        named(parameters, "sort")["schema"],
        json!({ "type": "string" })
    );
    assert_eq!(named(parameters, "x-trace")["in"], "header");
    assert!(named(parameters, "Authorization").is_null());
}

/// OA-12: a struct gives one parameter for each property, anything else one exploded parameter.
#[tokio::test]
async fn a_whole_query() {
    let document = document::<Of<QueryController>>(config()).await;
    let parameters = &document["paths"]["/q/filter"]["get"]["parameters"];
    assert_eq!(
        named(parameters, "searchText"),
        &json!({ "name": "searchText", "in": "query", "required": true,
                 "description": "Words to look for.", "schema": { "type": "string" } })
    );
    assert!(named(parameters, "pageSize").get("required").is_none());
    assert_eq!(
        named(parameters, "country")["schema"],
        json!({ "type": "string" })
    );
    for path in ["/q/map", "/q/either"] {
        let parameters = &document["paths"][path]["get"]["parameters"];
        assert_eq!(parameters.as_array().unwrap().len(), 1, "{path}");
        assert_eq!(parameters[0]["style"], "form");
        assert_eq!(parameters[0]["explode"], true);
    }
}

/// Reads two fields of the body and a custom value.
async fn fields<C>(
    _controller: Arc<C>,
    _name: String,
    _age: Option<u8>,
    _user: Value,
) -> Result<()> {
    Ok(())
}

/// Reads an optional body.
async fn maybe<C>(_controller: Arc<C>, _order: Option<CreateOrder>) -> Result<()> {
    Ok(())
}

/// Reads a required body.
async fn order<C>(_controller: Arc<C>, _order: CreateOrder) -> Result<()> {
    Ok(())
}

/// Reads nothing.
async fn nothing<C>(_controller: Arc<C>) -> Result<()> {
    Ok(())
}

controller!(
    BodyController,
    ControllerBuilder::new("b")
        .route(
            RouteBuilder::post("fields")
                .name("fields")
                .params((
                    body_field("name").to::<String>(),
                    body_field("age").to::<Option<u8>>(),
                    custom(|_| Ok("user")),
                ))
                .types([schema_of::<Option<u8>>()])
                .handler(fields)
        )
        .route(
            RouteBuilder::post("maybe")
                .name("maybe")
                .params((body().to::<Option<CreateOrder>>(),))
                .types([schema_of::<Option<CreateOrder>>()])
                .handler(maybe)
        )
        .route(
            RouteBuilder::post("order")
                .name("order")
                .params((body().to::<CreateOrder>(),))
                .types([schema_of::<CreateOrder>()])
                .handler(order)
        )
        .route(
            RouteBuilder::post("declared")
                .name("declared")
                .apply(api_body::<CreateOrder>())
                .handler(nothing)
        )
);

/// OA-13: the fields are one object, an optional body is not required, custom values are not listed.
#[tokio::test]
async fn bodies() {
    let document = document::<Of<BodyController>>(config()).await;
    let body = |path: &str| document["paths"][path]["post"]["requestBody"].clone();
    let fields = body("/b/fields");
    assert_eq!(fields["required"], true);
    assert_eq!(
        fields["content"]["application/json"]["schema"]["required"],
        json!(["name"])
    );
    assert!(
        document["paths"]["/b/fields"]["post"]
            .get("parameters")
            .is_none()
    );
    assert!(body("/b/maybe").get("required").is_none());
    assert_eq!(body("/b/order")["required"], true);
    assert_eq!(body("/b/declared"), body("/b/order"));
    assert_eq!(
        document["paths"]["/b/order"]["post"]["responses"]["201"],
        json!({ "description": "Created" })
    );
}

controller!(
    ResponsesController,
    ControllerBuilder::new("r")
        .apply(api_response(StatusCode::CONFLICT, "Of the controller"))
        .apply(api_response(StatusCode::FORBIDDEN, "No role"))
        .route(
            RouteBuilder::get("")
                .name("answer")
                .apply(api_response(StatusCode::CONFLICT, "Sold out"))
                .apply(
                    pravel::Decorators::new()
                        .apply(api_response_of::<String>(StatusCode::NOT_FOUND, "No order"))
                )
                .apply(api_response(StatusCode::OK, "Found"))
                .handler(number)
        )
);

/// OA-14: declared responses are added to the default one, one of a status replaces, and the route wins.
#[tokio::test]
async fn declared_responses() {
    let document = document::<Of<ResponsesController>>(config()).await;
    let responses = &document["paths"]["/r"]["get"]["responses"];
    let statuses: Vec<&String> = responses.as_object().unwrap().keys().collect();
    assert_eq!(statuses, ["200", "403", "404", "409"]);
    assert_eq!(responses["409"]["description"], "Sold out");
    assert_eq!(responses["200"]["description"], "Found");
    assert!(responses["200"]["content"]["text/html"].is_object());
    assert_eq!(
        responses["404"]["content"]["text/html"]["schema"],
        json!({ "type": "string" })
    );
}

/// Reads a path and a query parameter.
async fn find<C>(_controller: Arc<C>, _id: Value, _page: i64) -> Result<()> {
    Ok(())
}

controller!(
    DeclaredController,
    ControllerBuilder::new("d").route(
        RouteBuilder::get(":id")
            .name("find")
            .params((
                param("id"),
                query("page")
                    .pipe(DefaultValuePipe::new(1))
                    .pipe(ParseIntPipe),
            ))
            .apply(api_param::<u64>("id", "The order"))
            .apply(api_query::<i64>("page", ""))
            .apply(api_header::<String>("x-tenant", "Whose"))
            .handler(find)
    )
);
controller!(
    WrongController,
    ControllerBuilder::new("w").route(
        RouteBuilder::get(":id")
            .name("find_one")
            .apply(api_param::<u64>("ids", ""))
            .handler(nothing)
    )
);

/// A declared parameter replaces the one of an argument or is added; a path parameter must be in the path.
#[tokio::test]
async fn declared_parameters() {
    let document = document::<Of<DeclaredController>>(config()).await;
    let parameters = &document["paths"]["/d/{id}"]["get"]["parameters"];
    assert_eq!(parameters.as_array().unwrap().len(), 3);
    assert_eq!(named(parameters, "id")["description"], "The order");
    assert_eq!(named(parameters, "id")["schema"]["type"], "integer");
    assert!(named(parameters, "page").get("required").is_none());
    assert_eq!(named(parameters, "x-tenant")["required"], true);
    assert_eq!(
        failure::<Of<WrongController>>(config()).await,
        "openapi: `WrongController::find_one` declares the path parameter `ids`, but the path is `/w/:id`"
    );
}

/// Has a rule of `garde`.
#[derive(Serialize, JsonSchema, garde::Validate)]
pub struct Ruled {
    /// Not empty.
    #[garde(length(min = 1))]
    pub name: String,
}

/// Answers with a ruled value.
async fn ruled<C>(_controller: Arc<C>) -> Result<Ruled> {
    Ok(Ruled {
        name: "a".to_owned(),
    })
}

controller!(
    RuledController,
    ControllerBuilder::new("g").route(
        RouteBuilder::get("")
            .name("ruled")
            .types([schema_of::<Ruled>()])
            .handler(ruled)
    )
);

/// T-OA-19: `schemars` reads the rules of `garde`.
#[tokio::test]
async fn rules_reach_the_document() {
    let document = document::<Of<RuledController>>(config()).await;
    assert_eq!(
        document["components"]["schemas"]["Ruled"]["properties"]["name"]["minLength"],
        1
    );
}
