//! Routes: which operations a document has, and their ids, tags and security.

// Clippy allows these in test functions only, not in the helpers around them.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

mod common;

use std::sync::Arc;

use common::{Both, Of, config, document, failure};
use pravel::{
    ControllerBuilder, Factory, Result, RouteBuilder, StatusCode, VERSION_NEUTRAL, Version,
    VersioningOptions, param, query,
};
use pravel_openapi::{
    DocumentBuilder, SwaggerModule, api_bearer_auth, api_deprecated, api_description, api_exclude,
    api_no_security, api_operation, api_operation_id, api_security, api_tags, schema_of,
};
use serde_json::{Value, json};

/// Answers nothing.
async fn nothing<C>(_controller: Arc<C>) -> Result<()> {
    Ok(())
}

/// Answers with the parameter.
async fn one<C>(_controller: Arc<C>, id: Value) -> Result<Value> {
    Ok(id)
}

/// A type that nothing describes.
#[derive(serde::Serialize)]
pub struct Unknown;

/// Answers with a type without a schema.
async fn unknown<C>(_controller: Arc<C>) -> Result<Unknown> {
    Ok(Unknown)
}

controller!(
    CatsController,
    ControllerBuilder::new("cats")
        .route(RouteBuilder::get("").name("list").handler(nothing))
        .route(
            RouteBuilder::get(":id")
                .params((param("id"),))
                .name("find")
                .handler(one)
        )
        .route(RouteBuilder::all("any/*rest").name("any").handler(nothing))
        .route(RouteBuilder::head("head").name("peek").handler(nothing))
);

/// OA-1, OA-2, OA-4: prefix, parameters in braces, one operation for each method of `all`, no HEAD of a GET.
#[tokio::test]
async fn every_route_is_an_operation() {
    let mut app = Factory::create::<Of<CatsController>>().await.unwrap();
    app.set_global_prefix("api");
    app.init().await.unwrap();
    let document = SwaggerModule::create_document(&app, &config()).unwrap();
    common::check(document.as_value());
    let paths = document.as_value()["paths"].as_object().unwrap();
    let names: Vec<&String> = paths.keys().collect();
    assert_eq!(
        names,
        [
            "/api/cats",
            "/api/cats/any/{rest}",
            "/api/cats/head",
            "/api/cats/{id}"
        ]
    );
    let list: Vec<&String> = paths["/api/cats"].as_object().unwrap().keys().collect();
    assert_eq!(list, ["get"]);
    assert_eq!(
        paths["/api/cats"]["get"]["operationId"],
        "CatsController_list"
    );
    let any = paths["/api/cats/any/{rest}"].as_object().unwrap();
    assert!(any.len() >= 6);
    assert_eq!(any["post"]["operationId"], "CatsController_any_post");
    assert_eq!(any["get"]["parameters"][0]["name"], "rest");
    assert_eq!(
        any["get"]["parameters"][0]["description"],
        "May contain `/`."
    );
    assert_eq!(
        paths["/api/cats/head"]["head"]["operationId"],
        "CatsController_peek"
    );
    assert_eq!(document.to_json(), document.clone().to_json());
    assert!(document.to_json().contains("\n  \"openapi\": \"3.1.0\""));
}

/// `create_document` needs an initialized application.
#[tokio::test]
async fn create_document_needs_init() {
    let app = common::app::<Of<CatsController>>().await;
    let error = SwaggerModule::create_document(&app, &config()).unwrap_err();
    assert!(matches!(error, pravel::AppError::NotInitialized));
}

controller!(
    HiddenController,
    ControllerBuilder::new("hidden")
        .apply(api_exclude())
        .route(RouteBuilder::get("").name("secret").handler(unknown))
);
controller!(
    PartController,
    ControllerBuilder::new("part")
        .route(RouteBuilder::get("shown").name("shown").handler(nothing))
        .route(
            RouteBuilder::get("not")
                .name("not")
                .apply(api_exclude())
                .handler(unknown)
        )
);

/// OA-3: an excluded route or controller is left out, and its types are not checked.
#[tokio::test]
async fn excluded_routes_are_left_out() {
    let document = document::<Both<HiddenController, PartController>>(config()).await;
    let paths: Vec<&String> = document["paths"].as_object().unwrap().keys().collect();
    assert_eq!(paths, ["/part/shown"]);
}

controller!(
    ItemsController,
    ControllerBuilder::new("items")
        .apply(api_tags(["stock"]))
        .route(
            RouteBuilder::get("a")
                .name("a")
                .apply(api_tags(["sale", "stock"]))
                .handler(nothing)
        )
        .route(RouteBuilder::get("b").name("b").handler(nothing))
);

/// OA-5: the tags of both levels without duplicates, else the controller name without `Controller`.
#[tokio::test]
async fn tags_come_from_both_levels_or_the_name() {
    let document = document::<Both<ItemsController, CatsController>>(config()).await;
    let tags = |path: &str| document["paths"][path]["get"]["tags"].clone();
    assert_eq!(tags("/items/a"), json!(["stock", "sale"]));
    assert_eq!(tags("/items/b"), json!(["stock"]));
    assert_eq!(tags("/cats"), json!(["Cats"]));
}

controller!(
    IdController,
    ControllerBuilder::new("ids")
        .route(
            RouteBuilder::get("a")
                .name("a")
                .apply(api_operation_id("IdController_b"))
                .handler(nothing)
        )
        .route(RouteBuilder::get("b").name("b").handler(nothing))
        .route(RouteBuilder::get("c").name("b").handler(nothing))
);
controller!(
    TwiceController,
    ControllerBuilder::new("twice")
        .route(
            RouteBuilder::get("a")
                .name("a")
                .apply(api_operation_id("create"))
                .handler(nothing)
        )
        .route(
            RouteBuilder::get("b")
                .name("b")
                .apply(api_operation_id("create"))
                .handler(nothing)
        )
);

/// OA-4: an id that is taken gets a number; one given by hand twice fails.
#[tokio::test]
async fn operation_ids_are_unique() {
    let document = document::<Of<IdController>>(config()).await;
    let id = |path: &str| document["paths"][path]["get"]["operationId"].clone();
    assert_eq!(id("/ids/a"), "IdController_b");
    assert_eq!(id("/ids/b"), "IdController_b_2");
    assert_eq!(id("/ids/c"), "IdController_b_3");
    assert_eq!(
        failure::<Of<TwiceController>>(config()).await,
        "openapi: the operation id `create` is given to `TwiceController::a` and `TwiceController::b`"
    );
}

controller!(
    UriController,
    ControllerBuilder::new("v")
        .version(["1", "2"])
        .route(RouteBuilder::get("").name("list").handler(nothing))
);

/// OA-1, OA-4: versions in the path give one path each, with the version in the id.
#[tokio::test]
async fn uri_versions_give_one_path_each() {
    let mut app = common::app::<Of<UriController>>().await;
    app.enable_versioning(VersioningOptions::uri());
    app.init().await.unwrap();
    let document = SwaggerModule::create_document(&app, &config()).unwrap();
    let paths = &document.as_value()["paths"];
    assert_eq!(
        paths["/v1/v"]["get"]["operationId"],
        "UriController_list_v1"
    );
    assert_eq!(
        paths["/v2/v"]["get"]["operationId"],
        "UriController_list_v2"
    );
}

controller!(
    HeaderController,
    ControllerBuilder::new("h")
        .route(
            RouteBuilder::get("")
                .name("one")
                .version("1")
                .handler(nothing)
        )
        .route(
            RouteBuilder::get("")
                .name("two")
                .version("2")
                .handler(nothing)
        )
        .route(
            RouteBuilder::get("neutral")
                .name("any")
                .version(VERSION_NEUTRAL)
                .handler(nothing)
        )
        .route(
            RouteBuilder::get("old")
                .name("old")
                .version(Version::from("1"))
                .handler(nothing)
        )
);

/// Returns the document of [`HeaderController`] under header versioning, or the error.
async fn by_header(config: pravel_openapi::DocumentConfig) -> std::result::Result<Value, String> {
    let mut app = common::app::<Of<HeaderController>>().await;
    app.enable_versioning(VersioningOptions::header("x-api-version"));
    app.init().await.unwrap();
    let document = SwaggerModule::create_document(&app, &config);
    document
        .map(|document| document.as_value().clone())
        .map_err(|error| error.to_string())
}

/// OA-6: without a choice a route with several handlers fails.
#[tokio::test]
async fn several_versions_need_a_choice() {
    assert_eq!(
        by_header(config()).await.unwrap_err(),
        "openapi: `GET /h` has several versions, and the version is not in the path. Choose one with \
         `DocumentBuilder::for_version`"
    );
}

/// OA-6: the handler that names the version, else a neutral one, else no operation; the header is optional to ask for.
#[tokio::test]
async fn a_version_chooses_the_handler() {
    let second = by_header(DocumentBuilder::new().for_version("2").build())
        .await
        .unwrap();
    assert_eq!(
        second["paths"]["/h"]["get"]["operationId"],
        "HeaderController_two_v2"
    );
    assert!(second["paths"]["/h"]["get"].get("parameters").is_none());
    assert!(second["paths"]["/h/neutral"]["get"].is_object());
    assert!(second["paths"].get("/h/old").is_none());

    let config = DocumentBuilder::new().for_version_header("x-api-version", "1");
    let first = by_header(config.build()).await.unwrap();
    let get = &first["paths"]["/h"]["get"];
    assert_eq!(get["operationId"], "HeaderController_one_v1");
    assert_eq!(
        get["parameters"],
        json!([{ "in": "header", "name": "x-api-version", "required": true,
                 "schema": { "type": "string", "enum": ["1"] } }])
    );
    assert!(
        first["paths"]["/h/neutral"]["get"]
            .get("parameters")
            .is_none()
    );
}

controller!(
    SecureController,
    ControllerBuilder::new("s")
        .apply(api_security("key"))
        .route(RouteBuilder::get("a").name("a").handler(nothing))
        .route(
            RouteBuilder::get("b")
                .name("b")
                .apply(api_bearer_auth())
                .handler(nothing)
        )
        .route(
            RouteBuilder::get("c")
                .name("c")
                .apply(api_no_security())
                .handler(nothing)
        )
);

/// OA-16: the route wins over the controller, which wins over the requirement of every route; a scheme that is not
/// declared fails.
#[tokio::test]
async fn security_is_replaced_by_the_closer_level() {
    let config = DocumentBuilder::new()
        .add_bearer_auth()
        .add_security(
            "key",
            json!({ "type": "apiKey", "in": "header", "name": "x-key" }),
        )
        .add_security_requirements("bearer")
        .build();
    let document = document::<Both<SecureController, CatsController>>(config).await;
    let security = |path: &str| document["paths"][path]["get"]["security"].clone();
    assert_eq!(security("/s/a"), json!([{ "key": [] }]));
    assert_eq!(security("/s/b"), json!([{ "bearer": [] }]));
    assert_eq!(security("/s/c"), json!([]));
    assert_eq!(security("/cats"), json!([{ "bearer": [] }]));
    assert_eq!(
        document["components"]["securitySchemes"]["bearer"]["scheme"],
        "bearer"
    );
    let bare = DocumentBuilder::new().build();
    assert_eq!(
        failure::<Of<SecureController>>(bare).await,
        "openapi: `SecureController::a` needs the security scheme `key`, which is not declared. Add \
         `DocumentBuilder::add_bearer_auth` or `add_security`"
    );
}

controller!(
    TextController,
    ControllerBuilder::new("t")
        .route(
            RouteBuilder::get("one")
                .name("one")
                .comment(" Places an order.")
                .handler(nothing)
        )
        .route(
            RouteBuilder::get("two")
                .name("two")
                .comment(" Places an order for\n the caller. It can fail.\n\n Twice.")
                .handler(nothing)
        )
        .route(
            RouteBuilder::get("paragraphs")
                .name("paragraphs")
                .comment(" Places an order\n\n For the caller. Really.")
                .handler(nothing)
        )
        .route(
            RouteBuilder::get("replaced")
                .name("replaced")
                .comment(" Old. Kept.")
                .apply(api_operation("First"))
                .apply(api_operation("Second"))
                .apply(api_deprecated())
                .handler(nothing)
        )
        .route(
            RouteBuilder::get("described")
                .name("described")
                .comment(" Kept. Old.")
                .apply(api_description("New"))
                .handler(nothing)
        )
);

/// OA-17: the first sentence or paragraph is the summary; decorators win; comments can be turned off.
#[tokio::test]
async fn comments_become_summary_and_description() {
    let full = document::<Of<TextController>>(config()).await;
    let text = |path: &str| {
        let operation = &full["paths"][path]["get"];
        (
            operation["summary"].clone(),
            operation["description"].clone(),
        )
    };
    assert_eq!(text("/t/one"), (json!("Places an order."), Value::Null));
    assert_eq!(
        text("/t/two"),
        (
            json!("Places an order for the caller."),
            json!("It can fail.\n\nTwice.")
        )
    );
    assert_eq!(
        text("/t/paragraphs"),
        (json!("Places an order"), json!("For the caller. Really."))
    );
    assert_eq!(text("/t/replaced"), (json!("Second"), json!("Kept.")));
    assert_eq!(text("/t/described"), (json!("Kept."), json!("New")));
    assert_eq!(full["paths"]["/t/replaced"]["get"]["deprecated"], true);

    let silent = DocumentBuilder::new().without_comments().build();
    let silent = document::<Of<TextController>>(silent).await;
    assert!(silent["paths"]["/t/one"]["get"].get("summary").is_none());
    assert_eq!(silent["paths"]["/t/replaced"]["get"]["summary"], "Second");
}

controller!(
    InfoController,
    ControllerBuilder::new("i").route(
        RouteBuilder::post("")
            .name("make")
            .params((query("q"),))
            .types([schema_of::<String>()])
            .http_code(StatusCode::ACCEPTED)
            .handler(one)
    )
);

/// The builder fills `info`, `servers` and `tags`, and leaves out what is empty.
#[tokio::test]
async fn the_builder_describes_the_api() {
    let bare = document::<Of<InfoController>>(config()).await;
    assert_eq!(bare["info"], json!({ "title": "API", "version": "1.0" }));
    assert!(bare.get("servers").is_none() && bare.get("components").is_none());
    let config = DocumentBuilder::new()
        .set_title("Shop")
        .set_version("2")
        .set_description("*All* of it")
        .add_server("https://shop.example/v1")
        .add_tag("orders", "Orders")
        .build();
    let full = document::<Of<InfoController>>(config).await;
    assert_eq!(
        full["info"],
        json!({ "title": "Shop", "version": "2", "description": "*All* of it" })
    );
    assert_eq!(
        full["servers"],
        json!([{ "url": "https://shop.example/v1" }])
    );
    assert_eq!(
        full["tags"],
        json!([{ "name": "orders", "description": "Orders" }])
    );
    assert!(full["paths"]["/i"]["post"]["responses"]["202"].is_object());
}
