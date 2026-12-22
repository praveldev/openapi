//! Routes written with `#[controller]`: the document needs nothing but the derive, and equals the hand-written one.

// Clippy allows these in test functions only, not in the helpers around them.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::sync::Arc;

use pravel::prelude::*;
use pravel_openapi::{
    DocumentBuilder, JsonSchema, SwaggerModule, api_bearer_auth, api_response, api_response_of,
    api_tags, schema_of,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// A new order.
#[derive(Deserialize, JsonSchema)]
pub struct CreateOrderDto {
    /// Two capital letters, such as `VN`.
    pub country: String,
}

/// An order.
#[derive(Serialize, JsonSchema)]
pub struct Order {
    /// Its number.
    pub id: u64,
}

/// The routes of the orders, with macros.
mod with_macros {
    use super::*;

    /// Orders.
    pub struct OrdersController;

    #[controller("orders")]
    #[apply(api_bearer_auth())]
    impl OrdersController {
        /// Creates the controller.
        fn new() -> Self {
            Self
        }

        /// Places an order for the caller.
        #[post]
        #[apply(api_response(StatusCode::CONFLICT, "Sold out"))]
        pub async fn create(&self, #[body] dto: CreateOrderDto) -> Result<Order> {
            Ok(Order {
                id: dto.country.len() as u64,
            })
        }

        /// Finds one order.
        #[get(":id")]
        pub fn find(&self, #[param("id", ParseIntPipe)] id: i64) -> Order {
            Order {
                id: id.unsigned_abs(),
            }
        }
    }

    /// Owns the controller.
    #[module(controllers = [OrdersController])]
    pub struct OrdersModule;
}

/// The same routes by hand.
mod by_hand {
    use super::*;

    /// Orders.
    pub struct OrdersController;

    impl OrdersController {
        /// Places an order.
        async fn create(self: Arc<Self>, dto: CreateOrderDto) -> Result<Order> {
            Ok(Order {
                id: dto.country.len() as u64,
            })
        }

        /// Finds one order.
        async fn find(self: Arc<Self>, id: i64) -> Result<Order> {
            Ok(Order {
                id: id.unsigned_abs(),
            })
        }
    }

    impl pravel::Controller for OrdersController {
        type Injectables = ();

        /// Declares the routes.
        fn routes((): ()) -> ControllerBuilder<Self> {
            ControllerBuilder::new("orders")
                .apply(api_bearer_auth())
                .route(
                    RouteBuilder::post("")
                        .params((body().to::<CreateOrderDto>(),))
                        .comment("Places an order for the caller.")
                        .types([schema_of::<CreateOrderDto>(), schema_of::<Order>()])
                        .apply(api_response(StatusCode::CONFLICT, "Sold out"))
                        .handler(Self::create),
                )
                .route(
                    RouteBuilder::get(":id")
                        .params((param("id").pipe(ParseIntPipe),))
                        .comment("Finds one order.")
                        .types([schema_of::<i64>(), schema_of::<Order>()])
                        .handler(Self::find),
                )
        }
    }

    /// Owns the controller.
    pub struct OrdersModule;

    impl pravel::Module for OrdersModule {
        type Imports = ();

        /// Creates the module.
        async fn create((): ()) -> Result<Self> {
            Ok(Self)
        }

        /// Registers the controller.
        fn configure(self: &Arc<Self>, module: &mut pravel::ModuleBuilder) {
            module.controller(&Arc::new(OrdersController), ());
        }
    }
}

/// A type without a schema.
#[derive(Serialize)]
pub struct Unknown;

/// Routes whose types the macro cannot describe, or that a decorator describes.
mod other {
    use super::*;

    /// Other routes.
    pub struct OtherController;

    #[controller("other")]
    impl OtherController {
        /// Creates the controller.
        fn new() -> Self {
            Self
        }

        /// Cannot be named, so it is not described.
        #[get("hidden")]
        pub fn hidden(&self) -> impl Serialize + use<> {
            Unknown
        }

        /// Has no schema.
        #[get("unknown")]
        pub fn unknown(&self) -> Result<Unknown> {
            Ok(Unknown)
        }
    }

    /// Owns the controller.
    #[module(controllers = [OtherController])]
    pub struct OtherModule;

    /// Declared routes.
    pub struct DeclaredController;

    #[controller("declared")]
    #[apply(api_tags(["outer"]))]
    impl DeclaredController {
        /// Creates the controller.
        fn new() -> Self {
            Self
        }

        /// Answers. The attribute on top wins.
        #[get]
        #[apply(api_response(StatusCode::OK, "Top"))]
        #[apply(api_response_of::<Order>(StatusCode::OK, "Bottom"))]
        #[apply(api_tags(["inner"]))]
        pub fn find(&self) -> Unknown {
            Unknown
        }
    }

    /// Owns the controller.
    #[module(controllers = [DeclaredController])]
    pub struct DeclaredModule;
}

/// Initializes an application of `M` and returns its document.
async fn document<M: Module>() -> serde_json::Value {
    let mut app = Factory::create::<M>().await.unwrap();
    app.init().await.unwrap();
    let config = DocumentBuilder::new().add_bearer_auth().build();
    let document = SwaggerModule::create_document(&app, &config).unwrap();
    document.as_value().clone()
}

/// T-OA-1: body, answer, status, summary and tag need nothing, and the two forms give one document.
#[tokio::test]
async fn macros_and_hand_written_routes_give_one_document() {
    let written = document::<with_macros::OrdersModule>().await;
    let post = &written["paths"]["/orders"]["post"];
    assert_eq!(post["summary"], "Places an order for the caller.");
    assert_eq!(post["tags"], json!(["Orders"]));
    assert_eq!(post["operationId"], "OrdersController_create");
    assert_eq!(
        post["requestBody"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/CreateOrderDto"
    );
    assert_eq!(
        post["responses"]["201"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/Order"
    );
    assert_eq!(post["security"], json!([{ "bearer": [] }]));
    assert_eq!(written, document::<by_hand::OrdersModule>().await);
}

/// OA-9: a return type written `impl Trait` and one without a derive are both reported.
#[tokio::test]
async fn macro_routes_without_a_schema_fail() {
    let mut app = Factory::create::<other::OtherModule>().await.unwrap();
    SwaggerModule::setup("api", &mut app, DocumentBuilder::new().build());
    let error = app.init().await.unwrap_err().to_string();
    assert!(
        error.starts_with("openapi: 2 types have no schema:\n"),
        "{error}"
    );
    assert!(error.contains("the answer of `OtherController::hidden` (GET /other/hidden)"));
}

/// OA-5, OA-9, OA-17: tags of both levels, a declared response in place of a type without a schema, and the attribute
/// on top.
#[tokio::test]
async fn decorators_on_macro_routes() {
    let written = document::<other::DeclaredModule>().await;
    let get = &written["paths"]["/declared"]["get"];
    assert_eq!(get["tags"], json!(["outer", "inner"]));
    assert_eq!(get["responses"]["200"]["description"], "Top");
    assert!(get["responses"]["200"]["content"]["application/json"].is_object());
}
