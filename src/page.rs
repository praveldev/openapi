//! Swagger UI, embedded in the binary.

use pravel::{
    AxumAdapter, HeaderMap, Method, StatusCode,
    axum::{
        body::Body,
        http::{HeaderValue, Response, Uri, header},
        routing::get,
    },
};

/// The script of `swagger-ui-dist`, compressed. `scripts/update-swagger-ui.sh` writes it.
const SCRIPT: &[u8] = include_bytes!("../assets/swagger-ui-bundle.js.gz");

/// The style sheet of `swagger-ui-dist`, compressed. `scripts/update-swagger-ui.sh` writes it.
const STYLE: &[u8] = include_bytes!("../assets/swagger-ui.css.gz");

/// Starts Swagger UI. It is a file of its own because the page allows no inline script.
const INITIALIZER: &str = r##"window.ui = SwaggerUIBundle({
  url: document.getElementById("swagger-ui").getAttribute("data-url"),
  dom_id: "#swagger-ui",
  validatorUrl: null,
});
"##;

/// The page of one `setup`, for a request path without and with a trailing slash, and its policy.
#[derive(Clone, Default)]
pub(crate) struct Page {
    plain: String,
    slash: String,
    policy: String,
}

impl Page {
    /// Writes the page. `name` is the last segment of the path, to which the files are relative.
    pub(crate) fn new(name: &str, title: &str, servers: &[String]) -> Self {
        let title = escape(title);
        let name = escape(name);
        let html = |files: &str, document: &str| {
            format!(
                "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
                 <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
                 <title>{title}</title>\n\
                 <link rel=\"stylesheet\" href=\"{files}swagger-ui.css\">\n</head>\n<body>\n\
                 <div id=\"swagger-ui\" data-url=\"{document}\"></div>\n\
                 <script src=\"{files}swagger-ui-bundle.js\"></script>\n\
                 <script src=\"{files}swagger-initializer.js\"></script>\n</body>\n</html>\n"
            )
        };
        let mut connect = String::from("'self'");
        for origin in servers.iter().filter_map(|url| origin(url)) {
            connect.push(' ');
            connect.push_str(origin);
        }
        Self {
            plain: html(&format!("./{name}/"), &format!("./{name}-json")),
            slash: html("./", &format!("../{name}-json")),
            policy: format!(
                "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; \
                 connect-src {connect}; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
            ),
        }
    }
}

/// Escapes text for HTML content and for an attribute in double quotes.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Returns `scheme://host:port` of an absolute URL made of characters that a policy can hold. A relative URL is
/// covered by `'self'`.
fn origin(url: &str) -> Option<&str> {
    let start = url.find("://")?.saturating_add(3);
    let rest = url.get(start..)?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let origin = url.get(..start.saturating_add(end))?;
    let allowed = |c: char| c.is_ascii_alphanumeric() || ".-_:/[]".contains(c);
    origin.chars().all(allowed).then_some(origin)
}

/// Answers with a text of a media type, which the browser must not guess again.
fn answer(media_type: &'static str, body: impl Into<Body>) -> Response<Body> {
    let mut response = Response::new(body.into());
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(media_type));
    let nosniff = HeaderValue::from_static("nosniff");
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, nosniff);
    response
}

/// Answers with a compressed file, whatever `Accept-Encoding` says, or with 304 when the client has it.
fn file(
    media_type: &'static str,
    bytes: &'static [u8],
    tag: &'static str,
    request: &HeaderMap,
) -> Response<Body> {
    let known = request.get(header::IF_NONE_MATCH);
    let mut response = if known.is_some_and(|known| known == tag) {
        let mut response = answer(media_type, Body::empty());
        *response.status_mut() = StatusCode::NOT_MODIFIED;
        response
    } else {
        answer(media_type, bytes)
    };
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
    headers.insert(header::ETAG, HeaderValue::from_static(tag));
    response
}

/// Registers the page at `/{path}` and its files below it. `page` gives the text that `init` wrote.
pub(crate) fn routes(
    path: &str,
    adapter: &mut AxumAdapter,
    page: impl Fn() -> Page + Clone + Send + Sync + 'static,
) {
    let html = get(move |uri: Uri| {
        let page = page();
        async move {
            let slash = uri.path().ends_with('/');
            let body = if slash { page.slash } else { page.plain };
            let mut response = answer("text/html; charset=utf-8", body);
            if let Ok(policy) = HeaderValue::from_str(&page.policy) {
                response
                    .headers_mut()
                    .insert(header::CONTENT_SECURITY_POLICY, policy);
            }
            response
        }
    });
    adapter.add_route(&format!("/{path}"), Method::GET, html);
    let script = get(|headers: HeaderMap| async move {
        let media_type = "application/javascript; charset=utf-8";
        file(media_type, SCRIPT, "\"swagger-ui-5.36.0-js\"", &headers)
    });
    adapter.add_route(
        &format!("/{path}/swagger-ui-bundle.js"),
        Method::GET,
        script,
    );
    let style = get(|headers: HeaderMap| async move {
        let media_type = "text/css; charset=utf-8";
        file(media_type, STYLE, "\"swagger-ui-5.36.0-css\"", &headers)
    });
    adapter.add_route(&format!("/{path}/swagger-ui.css"), Method::GET, style);
    let initializer =
        get(|| async { answer("application/javascript; charset=utf-8", INITIALIZER) });
    let at = format!("/{path}/swagger-initializer.js");
    adapter.add_route(&at, Method::GET, initializer);
}
