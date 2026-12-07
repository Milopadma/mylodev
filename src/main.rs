use askama::Template;
use axum::{
    extract::Request,
    http::{header, Method, StatusCode},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Router,
};
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::net::TcpListener;

/// canonical origin for every public page; the apex host redirects here
const CANONICAL_ORIGIN: &str = "https://www.mylo.dev";

/// apex host that google indexed as a duplicate of the canonical www host
const APEX_HOST: &str = "mylo.dev";

/// canonical public pages listed in the sitemap; keep in sync with the router
const SITEMAP_PATHS: &[&str] = &["/", "/downpage", "/privacy-policy", "/sitemark/privacy"];

static HELLO_INDEX: AtomicUsize = AtomicUsize::new(0);

const HELLOS: &[&str] = &[
    "Hello",      // English
    "你好",       // Chinese
    "Halo",       // Indonesian
    "こんにちは", // Japanese
    "안녕하세요", // Korean
    "Bonjour",    // French
    "Hola",       // Spanish
    "Ciao",       // Italian
];

#[derive(Template)]
#[template(path = "index.html")]
struct IndexTemplate {
    hello: String,
}

async fn index() -> Html<String> {
    let template = IndexTemplate {
        hello: HELLOS[0].to_string(),
    };
    match template.render() {
        Ok(rendered) => {
            println!("Template rendered successfully");
            Html(rendered)
        }
        Err(e) => {
            println!("Template rendering error: {}", e);
            Html(format!("Template error: {}", e))
        }
    }
}

#[derive(Template)]
#[template(path = "sitemark-privacy.html")]
struct SitemarkPrivacyTemplate;

// privacy policy for the sitemark phone apps; the play console and app store listings link here
async fn sitemark_privacy() -> Html<String> {
    match SitemarkPrivacyTemplate.render() {
        Ok(rendered) => Html(rendered),
        Err(e) => {
            println!("Template rendering error: {}", e);
            Html(format!("Template error: {}", e))
        }
    }
}

#[derive(Template)]
#[template(path = "privacy-policy.html")]
struct PrivacyPolicyTemplate;

// privacy policy for the downpage iphone app; the app's plus sheet and its app store listing link here
async fn privacy_policy() -> (StatusCode, Html<String>) {
    match PrivacyPolicyTemplate.render() {
        Ok(rendered) => (StatusCode::OK, Html(rendered)),
        Err(e) => {
            println!("Template rendering error: {}", e);
            // the policy has to stay reachable, so point people at a way to ask for it
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Html(String::from(
                    "<p>The privacy policy couldn't load. Try again in a moment, or email <a href=\"mailto:hello@mylo.dev\">hello@mylo.dev</a> for a copy. <a href=\"/\">Go to mylo.dev</a></p>",
                )),
            )
        }
    }
}

#[derive(Template)]
#[template(path = "downpage.html")]
struct DownpageSupportTemplate;

// support page for the downpage iphone app; its app store listing uses this as the support url
async fn downpage_support() -> (StatusCode, Html<String>) {
    match DownpageSupportTemplate.render() {
        Ok(rendered) => (StatusCode::OK, Html(rendered)),
        Err(e) => {
            println!("Template rendering error: {}", e);
            // people land here when they need help, so the fallback still gives them a way to ask for it
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Html(String::from(
                    "<p>The Downpage support page couldn't load. Try again in a moment, or email <a href=\"mailto:hello@mylo.dev\">hello@mylo.dev</a> for help. <a href=\"/\">Go to mylo.dev</a></p>",
                )),
            )
        }
    }
}

async fn next_hello() -> Html<String> {
    let current = HELLO_INDEX.fetch_add(1, Ordering::Relaxed) + 1;
    let index = current % HELLOS.len();
    let hello = HELLOS[index];

    println!("Returning hello: {}", hello);
    // htmx swaps this text into the greeting element's innerHTML
    Html(hello.to_string())
}

/// serves crawl rules that point search engines at the canonical sitemap
async fn robots_txt() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        format!("User-agent: *\nAllow: /\n\nSitemap: {CANONICAL_ORIGIN}/sitemap.xml\n"),
    )
}

/// serves the xml sitemap of canonical public pages
async fn sitemap_xml() -> impl IntoResponse {
    let urls: String = SITEMAP_PATHS
        .iter()
        .map(|path| format!("  <url><loc>{CANONICAL_ORIGIN}{path}</loc></url>\n"))
        .collect();
    (
        [(header::CONTENT_TYPE, "application/xml; charset=utf-8")],
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n{urls}</urlset>\n"
        ),
    )
}

/// 301s get/head requests on the apex host to the same path on the canonical www host,
/// so google doesn't split signals between the two; other hosts (localhost, ips) pass through
async fn redirect_apex_to_www(request: Request, next: Next) -> Response {
    let is_read = request.method() == Method::GET || request.method() == Method::HEAD;
    let host = match request.headers().get(header::HOST) {
        Some(value) => value.to_str().unwrap_or(""),
        None => "",
    };
    let hostname = host.split(':').next().unwrap_or("");
    if !is_read || !hostname.eq_ignore_ascii_case(APEX_HOST) {
        return next.run(request).await;
    }
    let path_and_query = match request.uri().path_and_query() {
        Some(value) => value.as_str(),
        None => "/",
    };
    // explicit 301 (axum's Redirect::permanent sends 308); safe because only get/head reach here
    (
        StatusCode::MOVED_PERMANENTLY,
        [(
            header::LOCATION,
            format!("{CANONICAL_ORIGIN}{path_and_query}"),
        )],
    )
        .into_response()
}

/// builds the router with every route and the apex redirect
fn app() -> Router {
    Router::new()
        .route("/", get(index))
        .route("/home", get(index))
        .route("/test", get(index))
        .route("/privacy-policy", get(privacy_policy))
        .route("/downpage", get(downpage_support))
        .route("/sitemark/privacy", get(sitemark_privacy))
        .route("/robots.txt", get(robots_txt))
        .route("/sitemap.xml", get(sitemap_xml))
        .route("/next-hello", post(next_hello))
        .layer(middleware::from_fn(redirect_apex_to_www))
}

#[tokio::main]
async fn main() {
    let app = app();

    let listener = TcpListener::bind("0.0.0.0:3000").await.unwrap();
    println!("Server running on http://localhost:3000");

    axum::serve(listener, app).await.unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    /// sends a request with the given method, host and uri through the full router
    async fn send(method: Method, host: &str, uri: &str) -> Response {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::HOST, host)
            .body(Body::empty())
            .expect("valid test request");
        app().oneshot(request).await.expect("infallible router")
    }

    /// collects a response body into a string
    async fn body_text(response: Response) -> String {
        let bytes = response
            .into_body()
            .collect()
            .await
            .expect("readable body")
            .to_bytes();
        String::from_utf8(bytes.to_vec()).expect("utf-8 body")
    }

    fn header_value(response: &Response, name: header::HeaderName) -> String {
        match response.headers().get(name) {
            Some(value) => value.to_str().expect("ascii header").to_string(),
            None => String::new(),
        }
    }

    #[tokio::test]
    async fn apex_get_redirects_to_www_with_path_and_query() {
        let response = send(Method::GET, "mylo.dev", "/downpage?ref=x").await;
        assert_eq!(response.status(), StatusCode::MOVED_PERMANENTLY);
        assert_eq!(
            header_value(&response, header::LOCATION),
            "https://www.mylo.dev/downpage?ref=x"
        );
    }

    #[tokio::test]
    async fn apex_root_and_head_redirect() {
        let response = send(Method::HEAD, "MYLO.dev:443", "/").await;
        assert_eq!(response.status(), StatusCode::MOVED_PERMANENTLY);
        assert_eq!(
            header_value(&response, header::LOCATION),
            "https://www.mylo.dev/"
        );
    }

    #[tokio::test]
    async fn apex_post_is_not_redirected() {
        let response = send(Method::POST, "mylo.dev", "/next-hello").await;
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn www_and_local_hosts_are_served() {
        for host in ["www.mylo.dev", "localhost:3000", "127.0.0.1"] {
            let response = send(Method::GET, host, "/").await;
            assert_eq!(response.status(), StatusCode::OK, "host {host}");
        }
    }

    #[tokio::test]
    async fn robots_points_at_canonical_sitemap() {
        let response = send(Method::GET, "www.mylo.dev", "/robots.txt").await;
        assert_eq!(response.status(), StatusCode::OK);
        assert!(header_value(&response, header::CONTENT_TYPE).starts_with("text/plain"));
        let body = body_text(response).await;
        assert!(body.contains("User-agent: *"));
        assert!(body.contains("Sitemap: https://www.mylo.dev/sitemap.xml"));
    }

    #[tokio::test]
    async fn sitemap_lists_canonical_pages_that_resolve() {
        let response = send(Method::GET, "www.mylo.dev", "/sitemap.xml").await;
        assert_eq!(response.status(), StatusCode::OK);
        assert!(header_value(&response, header::CONTENT_TYPE).starts_with("application/xml"));
        let body = body_text(response).await;
        assert!(body.starts_with("<?xml"));
        for path in SITEMAP_PATHS {
            assert!(body.contains(&format!("<loc>https://www.mylo.dev{path}</loc>")));
            // every listed url must be a live 200 page
            let page = send(Method::GET, "www.mylo.dev", path).await;
            assert_eq!(page.status(), StatusCode::OK, "path {path}");
        }
        assert!(!body.contains("/home"));
        assert!(!body.contains("/test"));
    }

    #[tokio::test]
    async fn homepage_has_one_h1_and_valid_json_ld() {
        let body = body_text(send(Method::GET, "www.mylo.dev", "/").await).await;
        assert_eq!(body.matches("<h1").count(), 1);
        assert!(body.contains("PT MYLO TEKNOLOGI WIJAYA builds custom software"));

        let open = "<script type=\"application/ld+json\">";
        let start = body.find(open).expect("json-ld block") + open.len();
        let end = start + body[start..].find("</script>").expect("closed json-ld");
        let data: serde_json::Value =
            serde_json::from_str(&body[start..end]).expect("json-ld parses");
        let types: Vec<&str> = data["@graph"]
            .as_array()
            .expect("graph array")
            .iter()
            .filter_map(|node| node["@type"].as_str())
            .collect();
        assert_eq!(types, ["Organization", "WebSite"]);
    }
}
