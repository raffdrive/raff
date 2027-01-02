//! The website, packed inside the program.

use axkit::ApiError;
use axkit::axum::http::{HeaderMap, StatusCode, Uri, header};
use axkit::axum::response::{IntoResponse, Response};
use rust_embed::EmbeddedFile;

#[derive(rust_embed::Embed)]
#[folder = "../../web/build"]
#[allow_missing = true]
struct Files;

/// In `app.html`.
const WHO: &str = r#"<link rel="preload" href="/api/start" as="fetch" crossorigin="anonymous" />"#;

/// Nextcloud and OpenCloud wrote their public links in this way. Raff can have taken over their
/// address, and a link that moved has the same key. So old links still open.
fn old_link(path: &str) -> Option<Response> {
    let path = path.strip_prefix("/index.php").unwrap_or(path);
    let key = path.strip_prefix("/s/")?.split('/').next()?;
    let is_key =
        !key.is_empty() && key.bytes().all(|it| it.is_ascii_alphanumeric() || b"-_".contains(&it));
    let to = [(header::LOCATION, format!("/s#{key}"))];
    is_key.then(|| (StatusCode::FOUND, to).into_response())
}

/// A file of the website. Any other address is a page that the browser draws, so it gets the start
/// file.
pub async fn page(uri: Uri, headers: HeaderMap) -> Response {
    if let Some(answer) = old_link(uri.path()) {
        return answer;
    }
    let path = uri.path().trim_start_matches('/');
    let file = match Files::get(path) {
        Some(file) => file,
        // A page left open during an update may ask for parts that are gone. HTML would confuse it.
        None if ["_app/", "api/", "words/"].iter().any(|parts| path.starts_with(parts)) => {
            return ApiError::not_found("There is nothing here.").into_response();
        }
        None => match Files::get("200.html") {
            Some(file) => file,
            None => {
                return ApiError::internal("this program was built without the website")
                    .into_response();
            }
        },
    };
    send(file, &uri, &headers)
}

/// The port for public links: their page, and the files of the website that it needs. Every page
/// asks ahead who is logged in, but here nobody is.
pub async fn link_page(uri: Uri, headers: HeaderMap) -> Response {
    if let Some(answer) = old_link(uri.path()) {
        return answer;
    }
    let file = if uri.path() == "/s" {
        Files::get("200.html").map(|mut page| {
            page.data = String::from_utf8_lossy(&page.data).replace(WHO, "").into_bytes().into();
            page
        })
    } else {
        Files::get(uri.path().trim_start_matches('/'))
    };
    file.map_or_else(|| StatusCode::NOT_FOUND.into_response(), |file| send(file, &uri, &headers))
}

fn send(file: EmbeddedFile, uri: &Uri, headers: &HeaderMap) -> Response {
    let path = uri.path().trim_start_matches('/');
    let etag = format!("\"{}\"", hex(&file.metadata.sha256_hash()));
    // Vite puts a fingerprint in these names, so the same name never changes. The words in every
    // language have the version of the website in their address instead.
    let words = path.starts_with("words/") && uri.query().is_some();
    let cache = if path.starts_with("_app/immutable/") || words {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let shared = [
        (header::CACHE_CONTROL, cache),
        (header::ETAG, &etag),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "same-origin"),
        // Which scripts may run is written in the page itself, by SvelteKit.
        (header::CONTENT_SECURITY_POLICY, "frame-ancestors 'none'"),
    ];
    if headers.get(header::IF_NONE_MATCH).is_some_and(|known| known.as_bytes() == etag.as_bytes()) {
        return (StatusCode::NOT_MODIFIED, shared).into_response();
    }
    let kind = [(header::CONTENT_TYPE, file.metadata.mimetype())];
    (shared, kind, file.data).into_response()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use axkit::axum::body::to_bytes;

    use super::*;

    async fn get(path: &str, known: Option<&str>) -> Response {
        let mut headers = HeaderMap::new();
        if let Some(known) = known {
            headers.insert(header::IF_NONE_MATCH, known.parse().unwrap());
        }
        page(path.parse().unwrap(), headers).await
    }

    #[tokio::test]
    async fn an_unknown_address_is_a_page_but_never_a_script_or_an_answer() {
        for path in ["/_app/immutable/gone.js", "/api/nothing", "/words/xx.js"] {
            assert_eq!(get(path, None).await.status(), StatusCode::NOT_FOUND, "{path}");
        }
        // Needs the website. `./check` builds it first.
        if Files::get("200.html").is_none() {
            return;
        }
        let page = get("/some/folder", None).await;
        assert_eq!(page.headers()[header::CONTENT_TYPE], "text/html");
        assert_eq!(page.headers()[header::CACHE_CONTROL], "no-cache");
        let known = page.headers()[header::ETAG].to_str().unwrap();
        assert_eq!(get("/", Some(known)).await.status(), StatusCode::NOT_MODIFIED);
    }

    #[tokio::test]
    async fn the_page_of_a_link_does_not_ask_who_is_logged_in() {
        assert!(include_str!("../../../web/src/app.html").contains(WHO));
        for (path, is_there) in [("/s", true), ("/icon.svg", true), ("/", false), ("/login", false)]
        {
            let answer = link_page(path.parse().unwrap(), HeaderMap::new()).await;
            assert_eq!(answer.status().is_success(), is_there && Files::get("200.html").is_some());
            let text = to_bytes(answer.into_body(), usize::MAX).await.unwrap();
            assert!(!String::from_utf8_lossy(&text).contains("/api/start"), "{path}");
        }
    }

    #[tokio::test]
    async fn links_of_an_old_cloud_still_open() {
        for (path, to) in [
            ("/s/B7bcMrMyMeeambY", Some("/s#B7bcMrMyMeeambY")),
            ("/index.php/s/B7bcMrMyMeeambY/download", Some("/s#B7bcMrMyMeeambY")),
            ("/s/", None),
            ("/s/../api/start", None),
            ("/s/%0d%0aSet-Cookie", None),
            ("/shared/abc", None),
        ] {
            let uri: Uri = path.parse().unwrap();
            for answer in
                [page(uri.clone(), HeaderMap::new()).await, link_page(uri, HeaderMap::new()).await]
            {
                let location = answer.headers().get(header::LOCATION);
                assert_eq!(location.map(|it| it.to_str().unwrap()), to, "{path}");
            }
        }
    }

    #[tokio::test]
    async fn parts_with_a_fingerprint_are_kept_for_ever() {
        if Files::get("words/de.js").is_some() {
            for (path, stays) in [("/words/de.js?v=1", true), ("/words/de.js", false)] {
                let words = get(path, None).await;
                let cache = words.headers()[header::CACHE_CONTROL].to_str().unwrap();
                assert_eq!(cache.contains("immutable"), stays, "{path}");
            }
        }
        for path in Files::iter().filter(|path| path.starts_with("_app/immutable/")) {
            let part = get(&format!("/{path}"), None).await;
            assert!(part.headers()[header::CACHE_CONTROL].to_str().unwrap().contains("immutable"));
        }
    }
}
