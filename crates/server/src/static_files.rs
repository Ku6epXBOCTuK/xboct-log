use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::http::{Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use xboct_log_core::{APP_NAME, RelativePath};

pub const WEB_MANIFEST: &str = "xboct-log-web.json";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebDir {
    root: PathBuf,
}

#[derive(Deserialize)]
struct WebManifest {
    app: String,
    version: String,
}

impl WebDir {
    pub fn open(root: PathBuf) -> Result<Self, String> {
        let manifest_path = root.join(WEB_MANIFEST);
        let text = std::fs::read_to_string(&manifest_path)
            .map_err(|error| format!("cannot read {}: {error}", manifest_path.display()))?;
        let manifest: WebManifest = serde_json::from_str(&text)
            .map_err(|error| format!("cannot read {}: {error}", manifest_path.display()))?;
        if manifest.app != APP_NAME {
            return Err(format!(
                "{} belongs to {}, expected {APP_NAME}",
                manifest_path.display(),
                manifest.app
            ));
        }
        if manifest.version != env!("CARGO_PKG_VERSION") {
            return Err(format!(
                "{} is for version {}, this server is {APP_NAME} {}; install the matching web folder",
                manifest_path.display(),
                manifest.version,
                env!("CARGO_PKG_VERSION")
            ));
        }
        let index = root.join("index.html");
        if !index.is_file() {
            return Err(format!("{} is missing", index.display()));
        }
        Ok(Self { root })
    }

    pub async fn serve(&self, method: Method, uri: Uri) -> Response {
        if method != Method::GET && method != Method::HEAD {
            return (
                StatusCode::METHOD_NOT_ALLOWED,
                [(header::ALLOW, "GET, HEAD")],
            )
                .into_response();
        }

        let path = uri.path().trim_start_matches('/');
        let path = if path.is_empty() { "index.html" } else { path };

        if let Some(response) = self.path_response(path, &method).await {
            return response;
        }
        if !path.contains('.')
            && let Some(response) = self.path_response("index.html", &method).await
        {
            return response;
        }
        StatusCode::NOT_FOUND.into_response()
    }

    async fn path_response(&self, path: &str, method: &Method) -> Option<Response> {
        let relative = RelativePath::parse(path)?;
        self.file_response(&relative, method).await
    }

    async fn file_response(&self, relative: &RelativePath, method: &Method) -> Option<Response> {
        let data = tokio::fs::read(relative.resolve_under(&self.root))
            .await
            .ok()?;
        let mime = mime_guess::from_path(relative.as_path()).first_or_octet_stream();
        let headers = [
            (header::CONTENT_TYPE, mime.as_ref().to_owned()),
            (header::CACHE_CONTROL, cache_control(relative.as_path())),
        ];
        let body = if *method == Method::HEAD {
            Body::empty()
        } else {
            Body::from(data)
        };
        Some((headers, body).into_response())
    }
}

fn cache_control(path: &Path) -> String {
    if path.starts_with("_app/immutable/") {
        "public, max-age=31536000, immutable".to_owned()
    } else {
        "no-cache".to_owned()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use axum::body::to_bytes;

    use super::*;

    fn web_dir() -> PathBuf {
        let dir = xboct_log_test_support::scratch_dir("static");
        std::fs::create_dir_all(dir.join("_app/immutable")).unwrap();
        std::fs::write(dir.join("index.html"), "<html>spa</html>").unwrap();
        std::fs::write(dir.join("_app/immutable/app.js"), "console.log(1)").unwrap();
        write_manifest(&dir, APP_NAME, env!("CARGO_PKG_VERSION"));
        dir
    }

    fn write_manifest(dir: &Path, app: &str, version: &str) {
        std::fs::write(
            dir.join(WEB_MANIFEST),
            format!(r#"{{"app":"{app}","version":"{version}"}}"#),
        )
        .unwrap();
    }

    fn open(dir: &Path) -> WebDir {
        WebDir::open(dir.to_path_buf()).unwrap()
    }

    async fn get(web: &WebDir, path: &str) -> Response {
        let uri = path.parse().unwrap();
        web.serve(Method::GET, uri).await
    }

    #[test]
    fn opens_a_matching_web_folder() {
        let dir = web_dir();
        let web = open(&dir);
        assert_eq!(web.root, dir);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rejects_a_missing_manifest() {
        let dir = xboct_log_test_support::scratch_dir("static-missing-manifest");
        std::fs::write(dir.join("index.html"), "<html></html>").unwrap();
        let error = WebDir::open(dir.clone()).unwrap_err();
        assert!(error.contains(WEB_MANIFEST), "{error}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rejects_a_mismatched_version() {
        let dir = web_dir();
        write_manifest(&dir, APP_NAME, "0.0.0-other");
        let error = WebDir::open(dir.clone()).unwrap_err();
        assert!(error.contains("0.0.0-other"), "{error}");
        assert!(error.contains(env!("CARGO_PKG_VERSION")), "{error}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rejects_another_application() {
        let dir = web_dir();
        write_manifest(&dir, "other-app", env!("CARGO_PKG_VERSION"));
        let error = WebDir::open(dir.clone()).unwrap_err();
        assert!(error.contains("other-app"), "{error}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rejects_a_folder_without_index() {
        let dir = web_dir();
        std::fs::remove_file(dir.join("index.html")).unwrap();
        let error = WebDir::open(dir.clone()).unwrap_err();
        assert!(error.contains("index.html"), "{error}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn immutable_assets_are_cached_for_a_year() {
        assert_eq!(
            cache_control(Path::new("_app/immutable/chunks/app.js")),
            "public, max-age=31536000, immutable"
        );
    }

    #[test]
    fn other_files_are_revalidated() {
        assert_eq!(cache_control(Path::new("index.html")), "no-cache");
    }

    #[tokio::test]
    async fn serves_a_file_with_its_type_and_cache_header() {
        let dir = web_dir();
        let web = open(&dir);
        let response = get(&web, "/_app/immutable/app.js").await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "text/javascript");
        assert_eq!(
            response.headers()[header::CACHE_CONTROL],
            "public, max-age=31536000, immutable"
        );
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(&body[..], b"console.log(1)");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn every_page_falls_back_to_the_spa_shell() {
        let dir = web_dir();
        let web = open(&dir);
        let response = get(&web, "/tasks/LOG-1").await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(&body[..], b"<html>spa</html>");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_missing_script_is_not_replaced_by_the_shell() {
        let dir = web_dir();
        let web = open(&dir);
        assert_eq!(
            get(&web, "/missing.js").await.status(),
            StatusCode::NOT_FOUND
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn only_reads_are_allowed() {
        let dir = web_dir();
        let web = open(&dir);
        let response = web.serve(Method::POST, Uri::from_static("/")).await;
        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
        let _ = std::fs::remove_dir_all(dir);
    }
}
