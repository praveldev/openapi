//! The routes that serve the document and, with the feature `ui`, the page.

use std::sync::{Arc, OnceLock};

use pravel::{
    App, AxumAdapter, CompiledRoute, Method, Module,
    axum::{
        body::{Body, Bytes},
        http::{HeaderValue, Response, header},
        routing::get,
    },
};

use crate::{DocumentConfig, SwaggerOptions, document};

/// Answers with bytes of a media type, which the browser must not guess again.
fn reply(media_type: &'static str, body: impl Into<Body>) -> Response<Body> {
    let mut response = Response::new(body.into());
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(media_type));
    let nosniff = HeaderValue::from_static("nosniff");
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, nosniff);
    response
}

/// What `init` fills and requests read.
#[derive(Default)]
struct Served {
    document: Bytes,
    #[cfg(feature = "ui")]
    page: crate::page::Page,
}

/// Registers the document, and the page when asked, under `path`. The document is made by `init`.
pub(crate) fn setup<M: Module>(
    path: &str,
    app: &mut App<M, AxumAdapter>,
    config: DocumentConfig,
    options: SwaggerOptions,
) {
    let path = path.trim_matches('/').to_owned();
    let served: Arc<OnceLock<Served>> = Arc::new(OnceLock::new());
    let hook = served.clone();
    let empty = path.is_empty();
    #[cfg(feature = "ui")]
    let name = path.rsplit('/').next().unwrap_or_default().to_owned();
    app.on_routes(move |routes: &[CompiledRoute]| {
        if empty {
            return Err(document::error("`setup` needs a path, such as `api`"));
        }
        let text = format!("{:#}", document::build(routes, &config)?);
        hook.get_or_init(|| Served {
            document: text.into(),
            #[cfg(feature = "ui")]
            page: crate::page::Page::new(&name, &config.0.title, &config.0.servers),
        });
        Ok(())
    });
    // `None` after `init`, where `on_routes` has warned already.
    let Some(adapter) = app.get_http_adapter_mut() else {
        return;
    };
    if empty {
        return;
    }
    let document = served.clone();
    let answer = get(move || {
        let body = document.get().map(|served| served.document.clone());
        async move { reply("application/json; charset=utf-8", body.unwrap_or_default()) }
    });
    adapter.add_route(&format!("/{path}-json"), Method::GET, answer);
    #[cfg(feature = "ui")]
    if options.ui {
        crate::page::routes(&path, adapter, move || {
            served
                .get()
                .map(|served| served.page.clone())
                .unwrap_or_default()
        });
    }
    #[cfg(not(feature = "ui"))]
    let _ = options;
}
