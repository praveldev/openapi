//! The routes of `SwaggerModule::setup`: the document, the page and its files.

// Clippy allows these in test functions only, not in the helpers around them.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

mod common;

use std::sync::Arc;

use common::{Of, config};
use pravel::{CanActivate, ControllerBuilder, ExecutionContext, Result, RouteBuilder, StatusCode};
use pravel_openapi::{SwaggerModule, SwaggerOptions};
use pravel_testing::request;

/// Answers nothing.
async fn nothing<C>(_controller: Arc<C>) -> Result<()> {
    Ok(())
}

controller!(
    PingController,
    ControllerBuilder::new("ping").route(RouteBuilder::get("").name("ping").handler(nothing))
);
controller!(
    TakenController,
    ControllerBuilder::new("api-json").route(RouteBuilder::get("").name("taken").handler(nothing))
);

/// Refuses every request.
struct Closed;

impl CanActivate for Closed {
    /// Refuses.
    async fn can_activate(&self, _context: &ExecutionContext) -> Result<bool> {
        Ok(false)
    }
}

/// OA-18, OA-19: the document is served at `<path>-json`, outside the guards and the global prefix.
#[tokio::test]
async fn the_document_is_served() {
    let mut app = common::app::<Of<PingController>>().await;
    app.set_global_prefix("v1");
    app.use_global_guards(Closed);
    SwaggerModule::setup("/api", &mut app, config());
    app.init().await.unwrap();
    let client = request(&app);
    let answer = client.get("/api-json").send().await.unwrap();
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(
        answer.headers["content-type"],
        "application/json; charset=utf-8"
    );
    assert_eq!(answer.headers["x-content-type-options"], "nosniff");
    let made = SwaggerModule::create_document(&app, &config()).unwrap();
    assert_eq!(answer.text(), made.to_json());
    assert!(made.as_value()["paths"]["/v1/ping"].is_object());
    assert!(made.as_value()["paths"].get("/api-json").is_none());
    let guarded = client.get("/v1/ping").send().await.unwrap();
    assert_eq!(guarded.status, StatusCode::FORBIDDEN);
}

/// OA-18: a path that the application has fails `init`, and so does an empty one.
#[tokio::test]
async fn a_bad_path_fails_init() {
    let mut app = common::app::<Of<TakenController>>().await;
    SwaggerModule::setup("api", &mut app, config());
    let error = app.init().await.unwrap_err();
    assert!(
        matches!(error, pravel::AppError::InvalidRoute { .. }),
        "{error}"
    );

    let mut app = common::app::<Of<PingController>>().await;
    SwaggerModule::setup("/", &mut app, config());
    let error = app.init().await.unwrap_err().to_string();
    assert_eq!(error, "openapi: `setup` needs a path, such as `api`");
}

/// `setup` after `init` adds nothing.
#[tokio::test]
async fn setup_after_init_does_nothing() {
    let mut app = common::app::<Of<PingController>>().await;
    app.init().await.unwrap();
    SwaggerModule::setup("api", &mut app, config());
    let answer = request(&app).get("/api-json").send().await.unwrap();
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
}

/// `ui(false)` serves the document only.
#[tokio::test]
async fn the_page_can_be_left_out() {
    let mut app = common::app::<Of<PingController>>().await;
    let options = SwaggerOptions::new().ui(false);
    SwaggerModule::setup_with("api", &mut app, config(), options);
    app.init().await.unwrap();
    let client = request(&app);
    let document = client.get("/api-json").send().await.unwrap();
    assert_eq!(document.status, StatusCode::OK);
    let page = client.get("/api").send().await.unwrap();
    assert_eq!(page.status, StatusCode::NOT_FOUND);
}

/// Without the feature there is no page.
#[cfg(not(feature = "ui"))]
#[tokio::test]
async fn there_is_no_page_without_the_feature() {
    let mut app = common::app::<Of<PingController>>().await;
    SwaggerModule::setup("api", &mut app, config());
    app.init().await.unwrap();
    let page = request(&app).get("/api").send().await.unwrap();
    assert_eq!(page.status, StatusCode::NOT_FOUND);
}

/// Tests of the page and its files.
#[cfg(feature = "ui")]
mod page {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };

    use pravel::{Method, StatusCode};
    use pravel_openapi::{DocumentBuilder, SwaggerModule};
    use pravel_testing::request;
    use sha2::{Digest, Sha256};

    use super::{Of, PingController, common};

    /// SHA-256 of `swagger-ui-bundle.js` 5.36.0, as `scripts/update-swagger-ui.sh` pins it.
    const SCRIPT: &str = "sWTFoiU15A2uCMACcWdKZ+Q37BlQmMVfzt+P+sesPIg=";
    /// SHA-256 of `swagger-ui.css` 5.36.0.
    const STYLE: &str = "frn1oSXkvJs/C3GGm2bRo9fFAfly9T1E75HCrmxb2l4=";

    /// Unpacks gzip with the `gzip` of the system, which spares the crate a dependency for one test.
    fn unpack(bytes: &[u8]) -> Vec<u8> {
        let mut child = Command::new("gzip")
            .arg("-dc")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        let bytes = bytes.to_vec();
        let writer = std::thread::spawn(move || input.write_all(&bytes));
        let output = child.wait_with_output().unwrap();
        writer.join().unwrap().unwrap();
        assert!(output.status.success());
        output.stdout
    }

    /// Writes a digest in base64, as the spec and unpkg do.
    fn digest(bytes: &[u8]) -> String {
        let alphabet: Vec<char> = ('A'..='Z')
            .chain('a'..='z')
            .chain('0'..='9')
            .chain(['+', '/'])
            .collect();
        let digest = Sha256::digest(bytes);
        let mut text = String::new();
        for chunk in digest.chunks(3) {
            let mut block = [0_u8; 3];
            block[..chunk.len()].copy_from_slice(chunk);
            let bits = u32::from_be_bytes([0, block[0], block[1], block[2]]);
            for place in 0..4 {
                let six = (bits >> (18 - 6 * place)) & 63;
                text.push(if place <= chunk.len() {
                    alphabet[six as usize]
                } else {
                    '='
                });
            }
        }
        text
    }

    /// OA-18, OA-20, OA-21: the page, with and without a trailing slash, escapes the title and has a strict policy.
    #[tokio::test]
    async fn the_page() {
        let mut app = common::app::<Of<PingController>>().await;
        let config = DocumentBuilder::new()
            .set_title("A <b> & \"c\"")
            .add_server("https://one.example:8443/v1")
            .add_server("/relative")
            .add_server("https://bad;origin/x")
            .build();
        SwaggerModule::setup("docs/api", &mut app, config);
        app.init().await.unwrap();
        let client = request(&app);
        let plain = client.get("/docs/api").send().await.unwrap();
        assert_eq!(plain.status, StatusCode::OK);
        assert_eq!(plain.headers["content-type"], "text/html; charset=utf-8");
        assert_eq!(plain.headers["x-content-type-options"], "nosniff");
        assert_eq!(
            plain.headers["content-security-policy"],
            "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; \
             connect-src 'self' https://one.example:8443; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
        );
        let text = plain.text();
        assert!(text.contains("<title>A &lt;b&gt; &amp; &quot;c&quot;</title>"));
        assert!(text.contains("href=\"./api/swagger-ui.css\""));
        assert!(text.contains("data-url=\"./api-json\""));
        assert!(!text.contains("<script>"));
        let slash = client.get("/docs/api/").send().await.unwrap().text();
        assert!(slash.contains("href=\"./swagger-ui.css\""));
        assert!(slash.contains("data-url=\"../api-json\""));

        let initializer = client.get("/docs/api/swagger-initializer.js");
        let initializer = initializer.send().await.unwrap();
        assert_eq!(initializer.headers["x-content-type-options"], "nosniff");
        assert!(initializer.text().contains("validatorUrl: null"));
    }

    /// OA-22 and the pinned files: they are sent compressed with an `ETag` and unpack to the pinned checksums.
    #[tokio::test]
    async fn the_files_are_the_pinned_ones() {
        let mut app = common::app::<Of<PingController>>().await;
        SwaggerModule::setup("api", &mut app, common::config());
        app.init().await.unwrap();
        let client = request(&app);
        for (path, media_type, expected) in [
            (
                "/api/swagger-ui-bundle.js",
                "application/javascript; charset=utf-8",
                SCRIPT,
            ),
            ("/api/swagger-ui.css", "text/css; charset=utf-8", STYLE),
        ] {
            let asked = client
                .method(Method::GET, path)
                .header("accept-encoding", "identity");
            let answer = asked.send().await.unwrap();
            assert_eq!(answer.status, StatusCode::OK);
            assert_eq!(answer.headers["content-type"], media_type);
            assert_eq!(answer.headers["content-encoding"], "gzip");
            assert_eq!(answer.headers["x-content-type-options"], "nosniff");
            assert_eq!(digest(&unpack(&answer.body)), expected, "{path}");
            let tag = answer.headers["etag"].to_str().unwrap().to_owned();
            let again = client.get(path).header("if-none-match", &tag);
            let again = again.send().await.unwrap();
            assert_eq!(again.status, StatusCode::NOT_MODIFIED);
            assert!(again.body.is_empty());
        }
    }
}
