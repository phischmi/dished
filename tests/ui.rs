//! End-to-end tests of the web UI through the router: pages, recipes,
//! photos, sign-in and roles.

mod common;

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use common::{Session, body, get, get_as, jpeg, location, post_form, post_form_as, post_multipart};
use dished::db::{self, users::Role};
use tower::ServiceExt;

/// Create a recipe through the form; returns its id.
async fn add_recipe(app: &axum::Router, s: &Session, title: &str, status: &str) -> i64 {
    let photo = jpeg();
    let resp = post_multipart(
        app,
        s,
        "/recipes",
        &[
            ("title", title),
            ("servings", "2"),
            ("status", status),
            ("tags", "Pasta, schnell"),
            ("description", "Zitronig & cremig"),
            ("ing_qty_0", "250"),
            ("ing_unit_0", "g"),
            ("ing_name_0", "Spaghetti"),
            ("ing_cat_0", "dry_goods"),
            ("ing_text", "2 EL Butter\nSalz"),
            ("steps", "Nudeln kochen\nSauce rühren"),
        ],
        &[&photo],
    )
    .await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER, "{}", body(resp).await);
    location(&resp)
        .trim_start_matches("/recipes/")
        .split('?')
        .next()
        .unwrap()
        .parse()
        .unwrap()
}

#[tokio::test]
async fn all_pages_render_and_escape() {
    let t = common::setup().await;
    let app = t.app();
    let chef = t.chef().await;
    let id = add_recipe(&app, &chef, "<b>Pasta</b> al limone", "published").await;
    // One without a photo, for the placeholder.
    db::recipes::create(
        &t.db,
        &db::recipes::RecipeInput {
            title: "Ohne Foto".into(),
            servings: 2,
            ..Default::default()
        },
        &db::recipes::Origin::default(),
    )
    .await
    .unwrap();

    for path in [
        "/recipes",
        "/recipes?q=pasta",
        "/recipes?tag=pasta",
        "/recipes?drafts=1",
        "/recipes/new",
        &format!("/recipes/{id}"),
        &format!("/recipes/{id}?servings=5"),
        &format!("/recipes/{id}/edit"),
        &format!("/recipes/{id}/ingredients?servings=4"),
        "/users",
        "/settings",
        "/import",
        "/import/status",
        "/import/review",
        "/import/skipped",
        "/account",
        "/plan",
        "/plan?week=2026-01-05",
        "/plan?week=garbage",
        "/plan/add?day=2026-01-07&q=pasta",
        "/shopping",
        "/shopping/list",
        "/static/sse.min.js",
        "/healthz",
        "/.well-known/oauth-protected-resource",
        "/.well-known/oauth-authorization-server",
        "/sw.js",
        "/static/app.css",
        "/static/app.js",
        "/static/htmx.min.js",
        "/static/logo.svg",
        "/static/manifest.webmanifest",
        "/static/icon-192.png",
        "/static/apple-touch-icon.png",
    ] {
        let resp = get(&app, &chef, path).await;
        assert_eq!(resp.status(), StatusCode::OK, "{path}");
        let html = body(resp).await;
        assert!(
            !html.contains("<b>Pasta</b>"),
            "{path}: titles must be escaped"
        );
        // Static files are cached for good: pages must name them with ?v=.
        for (i, _) in html.match_indices("\"/static/") {
            let url = html[i + 1..].split('"').next().unwrap();
            assert!(
                url.contains("?v=") || url == "/static/manifest.webmanifest",
                "{path}: {url} without ?v="
            );
        }
        if html.contains("</html>") {
            assert!(
                html.contains(r#"<a href="https://github.com/phischmi/dished""#),
                "{path}: every page links to the source code (AGPL)"
            );
        }
    }
    let resp = get(&app, &chef, "/").await;
    assert_eq!(location(&resp), "/plan");
}

#[tokio::test]
async fn recipe_roundtrip_with_scaling_and_photos() {
    let t = common::setup().await;
    let app = t.app();
    let chef = t.chef().await;
    let id = add_recipe(&app, &chef, "Pasta al limone", "published").await;

    let r = db::recipes::full(&t.db, id).await.unwrap().unwrap();
    assert_eq!(r.tags, vec!["pasta", "schnell"]);
    assert_eq!(r.ingredients.len(), 3);
    assert!(r.ingredients[2].is_staple, "salt is a default staple");
    assert_eq!(r.steps.len(), 2);
    assert_eq!(r.images.len(), 1);

    // Scaled to 4 servings: 500 g, 4 EL.
    let html = body(
        get(
            &app,
            &chef,
            &format!("/recipes/{id}/ingredients?servings=4"),
        )
        .await,
    )
    .await;
    assert!(html.contains("500 g"), "{html}");
    assert!(html.contains("4 tbsp") || html.contains("4 EL"), "{html}");

    // Thumbnail and photo are served behind the login.
    let thumb = &r.images[0].thumb;
    let resp = get(&app, &chef, &format!("/images/thumbs/{thumb}")).await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(resp.headers()[header::CONTENT_TYPE], "image/jpeg");
    let resp = get_as(&app, None, &format!("/images/thumbs/{thumb}")).await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);

    // A second photo, made the cover, then deleted.
    let resp = post_multipart(
        &app,
        &chef,
        &format!("/recipes/{id}/photos"),
        &[],
        &[&jpeg()],
    )
    .await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let imgs = db::recipes::images(&t.db, id).await.unwrap();
    assert_eq!(imgs.len(), 2);
    post_form(
        &app,
        &chef,
        &format!("/recipes/{id}/photos/{}/cover", imgs[1].id),
        &[],
    )
    .await;
    let after = db::recipes::images(&t.db, id).await.unwrap();
    assert_eq!(after[0].id, imgs[1].id);
    post_form(
        &app,
        &chef,
        &format!("/recipes/{id}/photos/{}/delete", imgs[0].id),
        &[],
    )
    .await;
    assert_eq!(db::recipes::images(&t.db, id).await.unwrap().len(), 1);

    // Not an image: rejected, recipe stays.
    let resp = post_multipart(
        &app,
        &chef,
        &format!("/recipes/{id}/photos"),
        &[],
        &[b"<svg/>"],
    )
    .await;
    assert!(location(&resp).contains("err="));

    // Update keeps photos, replaces ingredients.
    let resp = post_multipart(
        &app,
        &chef,
        &format!("/recipes/{id}"),
        &[
            ("title", "Pasta al limone"),
            ("ing_name_0", "Linguine"),
            ("status", "published"),
        ],
        &[],
    )
    .await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let r = db::recipes::full(&t.db, id).await.unwrap().unwrap();
    assert_eq!(r.ingredients.len(), 1);
    assert_eq!(r.images.len(), 1);

    // Delete removes the files too.
    let file = r.images[0].file.clone();
    post_form(&app, &chef, &format!("/recipes/{id}/delete"), &[]).await;
    assert!(db::recipes::get(&t.db, id).await.unwrap().is_none());
    assert!(!t.dir.path().join("images").join(file).exists());
}

#[tokio::test]
async fn recipe_without_title_is_rejected() {
    let t = common::setup().await;
    let app = t.app();
    let chef = t.chef().await;
    let resp = post_multipart(
        &app,
        &chef,
        "/recipes",
        &[("title", " "), ("ing_name_0", "Mehl")],
        &[],
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let html = body(resp).await;
    assert!(html.contains("Mehl"), "the form keeps what was entered");
    assert_eq!(db::recipes::count(&t.db, true).await.unwrap(), 0);
}

#[tokio::test]
async fn guests_browse_but_do_not_edit() {
    let t = common::setup().await;
    let app = t.app();
    let chef = t.chef().await;
    let guest = t.guest().await;
    let published = add_recipe(&app, &chef, "Linsencurry", "published").await;
    let draft = add_recipe(&app, &chef, "Geheimrezept", "draft").await;

    // Browsing works, drafts stay hidden.
    let html = body(get(&app, &guest, "/recipes?drafts=1").await).await;
    assert!(html.contains("Linsencurry"));
    assert!(!html.contains("Geheimrezept"));
    assert!(!html.contains("/recipes/new"), "no edit buttons for guests");
    assert!(
        !html.contains("href=\"/users\""),
        "no user admin in the nav"
    );
    assert_eq!(
        get(&app, &guest, &format!("/recipes/{published}"))
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        get(&app, &guest, &format!("/recipes/{draft}"))
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(get(&app, &guest, "/account").await.status(), StatusCode::OK);

    // Everything that changes recipes, users or settings is chef-only.
    for path in [
        "/recipes/new",
        &format!("/recipes/{published}/edit"),
        "/users",
        "/settings",
        "/import",
        "/import/review",
        "/import/status",
        "/import/skipped",
    ] {
        assert_eq!(
            get(&app, &guest, path).await.status(),
            StatusCode::FORBIDDEN,
            "{path}"
        );
    }
    for path in [
        &format!("/recipes/{published}/delete"),
        "/users",
        "/settings",
        "/users/1/password",
        "/users/1/active",
        "/import/folder",
        "/import/review/1/approve",
        "/import/review/1/skip",
        "/import/skipped/1/draft",
        "/import/skipped/1/delete",
        "/settings/clients/revoke",
    ] {
        let resp = post_form(
            &app,
            &guest,
            path,
            &[("username", "x"), ("password", "longenough1")],
        )
        .await;
        assert_eq!(resp.status(), StatusCode::FORBIDDEN, "{path}");
    }
    let resp = post_multipart(&app, &guest, "/recipes", &[("title", "Hack")], &[]).await;
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    assert_eq!(db::recipes::count(&t.db, true).await.unwrap(), 2);
}

#[tokio::test]
async fn first_run_setup_creates_a_chef() {
    let t = common::setup().await;
    let state = t.state();
    let app = dished::web::router(state.clone(), tokio_util::sync::CancellationToken::new());

    // Fresh instance: everything leads to /setup.
    let resp = get_as(&app, None, "/recipes").await;
    assert!(location(&resp).starts_with("/setup"));
    assert_eq!(
        get_as(&app, None, "/healthz").await.status(),
        StatusCode::OK
    );
    assert_eq!(get_as(&app, None, "/setup").await.status(), StatusCode::OK);

    let mut form = [
        ("code", "WRONG-CODE-0000".to_string()),
        ("username", "philipp".to_string()),
        ("display_name", "Philipp".to_string()),
        ("password", "a long password".to_string()),
        ("password2", "a long password".to_string()),
    ];
    let pairs: Vec<(&str, &str)> = form.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let resp = post_form_as(&app, None, "/setup", &pairs).await;
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    form[0].1 = state.login.setup_code("http://x");
    let pairs: Vec<(&str, &str)> = form.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let resp = post_form_as(&app, None, "/setup", &pairs).await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let cookie = resp.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .to_string();
    assert!(cookie.contains("HttpOnly"));
    let session = Session(cookie.split(';').next().unwrap().to_string());
    let u = db::users::by_username(&t.db, "PHILIPP")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(u.role, "chef");
    assert_eq!(get(&app, &session, "/users").await.status(), StatusCode::OK);

    // Setup is closed now.
    let resp = get_as(&app, None, "/setup").await;
    assert!(location(&resp).starts_with("/login"));
    let resp = get_as(&app, None, "/recipes").await;
    assert!(location(&resp).starts_with("/login"));
}

#[tokio::test]
async fn login_with_user_name_and_password() {
    let t = common::setup().await;
    let app = t.app();
    t.user("jana", Role::Guest).await;

    let resp = post_form_as(
        &app,
        None,
        "/login",
        &[("username", "jana"), ("password", "wrong-password")],
    )
    .await;
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    let resp = post_form_as(
        &app,
        None,
        "/login",
        &[("username", "nobody"), ("password", "password-123")],
    )
    .await;
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    let resp = post_form_as(
        &app,
        None,
        "/login",
        &[
            ("username", "Jana"),
            ("password", "password-123"),
            ("next", "/account"),
        ],
    )
    .await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(location(&resp), "/account");
}

#[tokio::test]
async fn chef_manages_users() {
    let t = common::setup().await;
    let app = t.app();
    let chef = t.chef().await;
    let me = db::users::by_username(&t.db, "chef")
        .await
        .unwrap()
        .unwrap();

    // Create a guest.
    let resp = post_form(
        &app,
        &chef,
        "/users",
        &[
            ("username", "jana"),
            ("display_name", "Jana"),
            ("role", "guest"),
            ("password", "jana-password"),
        ],
    )
    .await;
    assert!(location(&resp).contains("ok="));
    let jana = db::users::by_username(&t.db, "jana")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(jana.role, "guest");
    // Name taken, too short password.
    let resp = post_form(
        &app,
        &chef,
        "/users",
        &[("username", "JANA"), ("password", "jana-password")],
    )
    .await;
    assert!(location(&resp).contains("err="));
    let resp = post_form(
        &app,
        &chef,
        "/users",
        &[("username", "max"), ("password", "short")],
    )
    .await;
    assert!(location(&resp).contains("err="));

    // Jana signs in; deactivating her ends the session.
    let hers = db::ui_sessions::create(&t.db, jana.id, None).await.unwrap();
    let jana_session = Session(format!("{}={hers}", dished::auth::COOKIE));
    assert_eq!(
        get(&app, &jana_session, "/recipes").await.status(),
        StatusCode::OK
    );
    post_form(
        &app,
        &chef,
        &format!("/users/{}/active", jana.id),
        &[("active", "0")],
    )
    .await;
    assert_eq!(
        get(&app, &jana_session, "/recipes").await.status(),
        StatusCode::SEE_OTHER
    );
    let resp = post_form_as(
        &app,
        None,
        "/login",
        &[("username", "jana"), ("password", "jana-password")],
    )
    .await;
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    post_form(
        &app,
        &chef,
        &format!("/users/{}/active", jana.id),
        &[("active", "1")],
    )
    .await;

    // Promote her; the chef cannot demote or deactivate themselves.
    post_form(
        &app,
        &chef,
        &format!("/users/{}", jana.id),
        &[("role", "chef"), ("display_name", "Jana M.")],
    )
    .await;
    let j = db::users::get(&t.db, jana.id).await.unwrap().unwrap();
    assert!(j.is_chef());
    assert_eq!(j.display_name, "Jana M.");
    let resp = post_form(
        &app,
        &chef,
        &format!("/users/{}", me.id),
        &[("role", "guest")],
    )
    .await;
    assert!(location(&resp).contains("err="));
    let resp = post_form(
        &app,
        &chef,
        &format!("/users/{}/active", me.id),
        &[("active", "0")],
    )
    .await;
    assert!(location(&resp).contains("err="));

    // Demote Jana again; then she is no longer chef. The last chef stays.
    post_form(
        &app,
        &chef,
        &format!("/users/{}", jana.id),
        &[("role", "guest")],
    )
    .await;
    assert!(
        !db::users::get(&t.db, jana.id)
            .await
            .unwrap()
            .unwrap()
            .is_chef()
    );

    // A generated password is shown once and works.
    let resp = post_form(
        &app,
        &chef,
        &format!("/users/{}/password", jana.id),
        &[("password", "")],
    )
    .await;
    let loc = location(&resp);
    assert!(loc.contains("ok="));
    let msg: String = url::form_urlencoded::parse(loc.split_once('?').unwrap().1.as_bytes())
        .find(|(k, _)| k == "ok")
        .unwrap()
        .1
        .into_owned();
    let pw = msg.split(": ").nth(1).unwrap().split(' ').next().unwrap();
    let resp = post_form_as(
        &app,
        None,
        "/login",
        &[("username", "jana"), ("password", pw)],
    )
    .await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER, "{msg}");
}

#[tokio::test]
async fn household_settings() {
    let t = common::setup().await;
    let app = t.app();
    let chef = t.chef().await;
    post_form(
        &app,
        &chef,
        "/settings",
        &[
            ("default_servings", "4"),
            ("staples", "Salz, Pfeffer,  Brühe"),
        ],
    )
    .await;
    let h = db::settings::household(&t.db).await.unwrap();
    assert_eq!(h.default_servings, 4);
    assert_eq!(h.staples, vec!["Salz", "Pfeffer", "Brühe"]);
}

#[tokio::test]
async fn own_password_and_name() {
    let t = common::setup().await;
    let app = t.app();
    let guest = t.guest().await;
    let resp = post_form(
        &app,
        &guest,
        "/account/password",
        &[
            ("current", "password-123"),
            ("password", "a new password"),
            ("password2", "a new password"),
        ],
    )
    .await;
    assert!(location(&resp).contains("ok="));
    post_form(&app, &guest, "/account/name", &[("display_name", "Gästin")]).await;
    let u = db::users::by_username(&t.db, "guest")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(u.display_name, "Gästin");
}

#[tokio::test]
async fn cross_site_posts_are_blocked() {
    let t = common::setup().await;
    let app = t.app();
    let chef = t.chef().await;
    let resp = app
        .clone()
        .oneshot(
            Request::post("/settings")
                .header(header::COOKIE, &chef.0)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .header("sec-fetch-site", "cross-site")
                .body(Body::from("default_servings=9"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

/// Same footer wording as oxwire, easy-rustic and dial-in (see CLAUDE.md).
#[tokio::test]
async fn footer_follows_language() {
    let t = common::setup().await;
    let app = t.app();
    let chef = t.chef().await;
    for (lang, want, other) in [
        ("de", "mit ❤️ und 🤖 programmiert", "coded with"),
        ("en", "coded with ❤️ and 🤖", "programmiert"),
    ] {
        let resp = app
            .clone()
            .oneshot(
                Request::get("/recipes")
                    .header(header::COOKIE, format!("dished_lang={lang}; {}", chef.0))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let html = body(resp).await;
        let footer = &html[html.find("<footer").expect("footer")..];
        assert!(footer.contains(want), "{lang}: {footer}");
        assert!(!footer.contains(other), "{lang}: {footer}");
    }
}

#[tokio::test]
async fn guest_role_label_is_translated() {
    let t = common::setup().await;
    let app = t.app();
    let chef = t.chef().await;
    let resp = app
        .clone()
        .oneshot(
            Request::get("/users")
                .header(header::COOKIE, format!("dished_lang=de; {}", chef.0))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let html = body(resp).await;
    assert!(html.contains("Küchenchef"));
    assert!(html.contains("Gast"));
}
