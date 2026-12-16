#![allow(dead_code)]

use std::sync::Arc;

use axum::{
    body::Body,
    http::{Request, header},
    response::Response,
};
use dished::{
    app::AppState,
    config::Config,
    db::{self, users::Role},
};
use tower::ServiceExt;

pub struct TestEnv {
    pub db: db::Db,
    pub cfg: Config,
    pub dir: tempfile::TempDir,
}

pub async fn setup() -> TestEnv {
    let dir = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}", dir.path().join("test.db").display());
    let db = db::connect(&url).await.unwrap();
    TestEnv {
        db,
        cfg: Config::for_tests(url, dir.path().to_path_buf()),
        dir,
    }
}

/// A signed-in browser: its session cookie.
#[derive(Clone)]
pub struct Session(pub String);

impl TestEnv {
    pub fn state(&self) -> AppState {
        AppState::new(self.db.clone(), Arc::new(self.cfg.clone())).unwrap()
    }

    pub fn app(&self) -> axum::Router {
        dished::web::router(self.state(), tokio_util::sync::CancellationToken::new())
    }

    /// Create a user directly and sign them in.
    pub async fn user(&self, name: &str, role: Role) -> Session {
        let hash = dished::auth::hash_password("password-123").await.unwrap();
        let id = db::users::create(&self.db, name, name, &hash, role)
            .await
            .unwrap();
        let token = db::ui_sessions::create(&self.db, id, None).await.unwrap();
        Session(format!("{}={token}", dished::auth::COOKIE))
    }

    pub async fn chef(&self) -> Session {
        self.user("chef", Role::Chef).await
    }

    pub async fn guest(&self) -> Session {
        self.user("guest", Role::Guest).await
    }
}

pub async fn body(resp: Response) -> String {
    let b = axum::body::to_bytes(resp.into_body(), 16 * 1024 * 1024)
        .await
        .unwrap();
    String::from_utf8_lossy(&b).into_owned()
}

fn with_session(
    r: axum::http::request::Builder,
    s: Option<&Session>,
) -> axum::http::request::Builder {
    match s {
        Some(s) => r.header(header::COOKIE, &s.0),
        None => r,
    }
}

pub async fn get_as(app: &axum::Router, s: Option<&Session>, path: &str) -> Response {
    app.clone()
        .oneshot(
            with_session(Request::get(path), s)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
}

pub async fn get(app: &axum::Router, s: &Session, path: &str) -> Response {
    get_as(app, Some(s), path).await
}

/// A same-origin form post, as a browser sends it.
pub async fn post_form_as(
    app: &axum::Router,
    s: Option<&Session>,
    path: &str,
    form: &[(&str, &str)],
) -> Response {
    let body: String = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(form)
        .finish();
    app.clone()
        .oneshot(
            with_session(Request::post(path), s)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .header("sec-fetch-site", "same-origin")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap()
}

pub async fn post_form(
    app: &axum::Router,
    s: &Session,
    path: &str,
    form: &[(&str, &str)],
) -> Response {
    post_form_as(app, Some(s), path, form).await
}

/// A same-origin multipart post: text fields plus files in `photos`.
pub async fn post_multipart(
    app: &axum::Router,
    s: &Session,
    path: &str,
    fields: &[(&str, &str)],
    photos: &[&[u8]],
) -> Response {
    let boundary = "XdishedBoundaryX";
    let mut body = Vec::new();
    for (k, v) in fields {
        body.extend_from_slice(
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n")
                .as_bytes(),
        );
    }
    for p in photos {
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"photos\"; filename=\"p.jpg\"\r\n\
                 Content-Type: image/jpeg\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(p);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    app.clone()
        .oneshot(
            Request::post(path)
                .header(header::COOKIE, &s.0)
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .header("sec-fetch-site", "same-origin")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap()
}

pub fn location(resp: &Response) -> String {
    resp.headers()
        .get(header::LOCATION)
        .expect("redirect")
        .to_str()
        .unwrap()
        .to_string()
}

/// A real 40×20 JPEG.
pub fn jpeg() -> Vec<u8> {
    let img = image::RgbImage::from_fn(40, 20, |x, _| image::Rgb([x as u8 * 6, 120, 60]));
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new(&mut out)
        .encode_image(&img)
        .unwrap();
    out
}
