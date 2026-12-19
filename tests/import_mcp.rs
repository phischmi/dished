//! End-to-end: Instagram export upload, OAuth as claude.ai performs it, the
//! MCP import tools and the review of the drafts.

mod common;

use std::{io::Write, sync::Arc, time::Duration};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use dished::{
    app::AppState,
    config::Secret,
    db::{self, users::Role},
};
use reqwest::{StatusCode, header};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

const REDIRECT: &str = "https://claude.ai/api/mcp/auth_callback";

struct Server {
    base: String,
    http: reqwest::Client,
    state: AppState,
    env: common::TestEnv,
}

async fn start(static_token: Option<&str>) -> Server {
    let mut env = common::setup().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    env.cfg.public_url = url::Url::parse(&base).unwrap();
    env.cfg.mcp_static_token = static_token.map(|t| Secret(t.into()));
    let state = AppState::new(env.db.clone(), Arc::new(env.cfg.clone())).unwrap();
    state.images.ensure_dir().await.unwrap();
    let app = dished::web::router(state.clone(), CancellationToken::new());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    Server {
        base,
        http,
        state,
        env,
    }
}

impl Server {
    fn get(&self, s: &common::Session, path: &str) -> reqwest::RequestBuilder {
        self.http
            .get(format!("{}{path}", self.base))
            .header(header::COOKIE, &s.0)
    }

    fn post(&self, s: &common::Session, path: &str) -> reqwest::RequestBuilder {
        self.http
            .post(format!("{}{path}", self.base))
            .header(header::COOKIE, &s.0)
            .header("Sec-Fetch-Site", "same-origin")
    }

    async fn wait_for_import(&self) -> dished::import::Job {
        for _ in 0..200 {
            if let Some(j) = self.state.importer.status()
                && !j.running
            {
                return j;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("import did not finish");
    }
}

/// How Instagram writes non-ASCII text into its JSON: every UTF-8 byte as
/// its own `\u00XX` escape.
fn instagram_escape(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'\n' => "\\n".to_string(),
            b'"' => "\\\"".to_string(),
            0x20..=0x7e => (b as char).to_string(),
            _ => format!("\\u{b:04x}"),
        })
        .collect()
}

const SPAETZLE: &str = "Käsespätzle 🧀 wie bei Oma!\n\nFür 4 Personen:\n400 g Mehl\n4 Eier\n\
                        200 g Bergkäse\n2 Zwiebeln\nSalz\n\nTeig schlagen, Spätzle schaben, mit \
                        Käse schichten. #spätzle #comfortfood";

/// A small export as a ZIP inside a top folder: a recipe, a holiday carousel
/// with a video, and a second recipe.
fn export_zip() -> Vec<u8> {
    let jpeg = common::jpeg();
    let posts = format!(
        r#"[
          {{"media": [{{"uri": "media/posts/202301/spaetzle.jpg", "creation_timestamp": 1673000000,
                       "title": "{}"}}]}},
          {{"media": [{{"uri": "media/posts/202302/beach1.jpg", "creation_timestamp": 1675000000, "title": ""}},
                      {{"uri": "media/posts/202302/beach2.jpg", "creation_timestamp": 1675000000, "title": ""}},
                      {{"uri": "media/posts/202302/waves.mp4", "creation_timestamp": 1675000000, "title": ""}}],
            "title": "{}", "creation_timestamp": 1675000000}},
          {{"media": [{{"uri": "media/posts/202303/pasta.jpg", "creation_timestamp": 1678000000,
                       "title": "Cremige Pasta al limone\n250 g Spaghetti\n1 Zitrone\n100 ml Sahne"}}]}}
        ]"#,
        instagram_escape(SPAETZLE),
        instagram_escape("Urlaub am Meer ☀️"),
    );
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    for (name, bytes) in [
        (
            "instagram-export/your_instagram_activity/content/posts_1.json",
            posts.as_bytes(),
        ),
        ("instagram-export/media/posts/202301/spaetzle.jpg", &jpeg),
        ("instagram-export/media/posts/202302/beach1.jpg", &jpeg),
        ("instagram-export/media/posts/202302/beach2.jpg", &jpeg),
        (
            "instagram-export/media/posts/202302/waves.mp4",
            b"not a video",
        ),
        ("instagram-export/media/posts/202303/pasta.jpg", &jpeg),
    ] {
        zip.start_file(name, opts).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

async fn mcp(s: &Server, token: &str, id: i64, method: &str, params: Value) -> (StatusCode, Value) {
    let resp = s
        .http
        .post(format!("{}/mcp", s.base))
        .bearer_auth(token)
        .header(header::ACCEPT, "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2025-06-18")
        .json(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
        .send()
        .await
        .unwrap();
    let status = resp.status();
    let ctype = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let text = resp.text().await.unwrap();
    let body = if ctype.starts_with("text/event-stream") {
        let data = text
            .lines()
            .filter_map(|l| l.strip_prefix("data:"))
            .map(str::trim)
            .rfind(|l| !l.is_empty())
            .unwrap_or("null")
            .to_string();
        serde_json::from_str(&data).unwrap_or(Value::Null)
    } else {
        serde_json::from_str(&text).unwrap_or(Value::String(text))
    };
    (status, body)
}

async fn call(s: &Server, token: &str, name: &str, args: Value) -> Value {
    let (st, r) = mcp(
        s,
        token,
        7,
        "tools/call",
        json!({ "name": name, "arguments": args }),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{r}");
    r
}

fn tool_json(result: &Value) -> Value {
    assert_ne!(result["result"]["isError"], json!(true), "{result}");
    if let Some(sc) = result["result"].get("structuredContent") {
        return sc.clone();
    }
    let text = result["result"]["content"][0]["text"].as_str().unwrap();
    serde_json::from_str(text).unwrap()
}

fn nonce(html: &str) -> String {
    html.split("name=\"nonce\" value=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap()
        .to_string()
}

/// The OAuth flow as claude.ai performs it, with `chef` allowing access.
async fn oauth_login(s: &Server, chef: &common::Session, guest: &common::Session) -> String {
    // Discovery via 401.
    let r = s
        .http
        .post(format!("{}/mcp", s.base))
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    let www = r.headers()[header::WWW_AUTHENTICATE]
        .to_str()
        .unwrap()
        .to_string();
    let prm_url = www.split('"').nth(1).unwrap().to_string();
    let prm: Value = s
        .http
        .get(&prm_url)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(prm["resource"], format!("{}/mcp", s.base));
    let asm: Value = s
        .http
        .get(format!(
            "{}/.well-known/oauth-authorization-server",
            prm["authorization_servers"][0].as_str().unwrap()
        ))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();

    // Dynamic client registration; other redirect targets are refused.
    let bad = s
        .http
        .post(asm["registration_endpoint"].as_str().unwrap())
        .json(&json!({ "client_name": "Evil", "redirect_uris": ["https://evil.example/cb"] }))
        .send()
        .await
        .unwrap();
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
    let reg: Value = s
        .http
        .post(asm["registration_endpoint"].as_str().unwrap())
        .json(&json!({ "client_name": "Claude", "redirect_uris": [REDIRECT] }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let client_id = reg["client_id"].as_str().unwrap().to_string();

    let verifier = "v".repeat(50);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let query = [
        ("response_type", "code"),
        ("client_id", client_id.as_str()),
        ("redirect_uri", REDIRECT),
        ("state", "st4te"),
        ("code_challenge", challenge.as_str()),
        ("code_challenge_method", "S256"),
    ];

    // Not signed in: to the login. A guest may not allow access.
    let r = s
        .http
        .get(format!("{}/oauth/authorize", s.base))
        .query(&query)
        .send()
        .await
        .unwrap();
    assert!(r.status().is_redirection());
    assert!(
        r.headers()[header::LOCATION]
            .to_str()
            .unwrap()
            .starts_with("/login")
    );
    let r = s
        .get(guest, "/oauth/authorize")
        .query(&query)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);

    let page = s
        .get(chef, "/oauth/authorize")
        .query(&query)
        .send()
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let html = page.text().await.unwrap();
    assert!(html.contains("Claude"), "{html}");
    let nonce = nonce(&html);

    // The nonce belongs to the chef who opened the page.
    let r = s
        .post(guest, "/oauth/authorize")
        .form(&[("nonce", nonce.as_str()), ("decision", "allow")])
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);

    let r = s
        .post(chef, "/oauth/authorize")
        .form(&[("nonce", nonce.as_str()), ("decision", "allow")])
        .send()
        .await
        .unwrap();
    assert!(r.status().is_redirection(), "{}", r.status());
    let loc = url::Url::parse(r.headers()[header::LOCATION].to_str().unwrap()).unwrap();
    assert!(loc.as_str().starts_with(REDIRECT));
    let q: std::collections::HashMap<_, _> = loc.query_pairs().into_owned().collect();
    assert_eq!(q["state"], "st4te");

    let tokens: Value = s
        .http
        .post(asm["token_endpoint"].as_str().unwrap())
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", q["code"].as_str()),
            ("redirect_uri", REDIRECT),
            ("client_id", client_id.as_str()),
            ("code_verifier", verifier.as_str()),
        ])
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(tokens["token_type"], "Bearer", "{tokens}");
    tokens["access_token"].as_str().unwrap().to_string()
}

fn draft(title: &str, ingredients: Value) -> Value {
    json!({ "title": title, "ingredients": ingredients, "steps": ["Kochen."] })
}

#[tokio::test]
async fn import_mcp_drafts_and_review() {
    let s = start(None).await;
    let chef = s.env.chef().await;
    let guest = s.env.guest().await;

    // An existing recipe the second import draft duplicates.
    let existing = db::recipes::create(
        &s.state.db,
        &db::recipes::RecipeInput {
            title: "Pasta al Limone".into(),
            servings: 2,
            ingredients: vec![],
            ..Default::default()
        },
        &db::recipes::Origin::default(),
    )
    .await
    .unwrap();

    // Guests cannot import.
    let r = s.get(&guest, "/import").send().await.unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);

    // Upload the export.
    let form = reqwest::multipart::Form::new().part(
        "export",
        reqwest::multipart::Part::bytes(export_zip()).file_name("instagram.zip"),
    );
    let r = s
        .post(&chef, "/import/upload")
        .multipart(form)
        .send()
        .await
        .unwrap();
    assert!(r.status().is_redirection());
    assert!(
        r.headers()[header::LOCATION]
            .to_str()
            .unwrap()
            .contains("ok=")
    );
    let job = s.wait_for_import().await;
    assert_eq!(job.failure, None, "{job:?}");
    assert_eq!((job.posts_seen, job.new_posts, job.known), (3, 3, 0));
    assert_eq!((job.photos, job.videos), (4, 1));
    let uploads = s.env.cfg.import_dir().join(".uploads");
    assert_eq!(
        std::fs::read_dir(&uploads).unwrap().count(),
        0,
        "upload removed"
    );

    // The same export again, from the import folder: nothing new.
    std::fs::write(s.env.cfg.import_dir().join("export.zip"), export_zip()).unwrap();
    let html = s
        .get(&chef, "/import")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(html.contains("export.zip"));
    assert!(!html.contains(".uploads"));
    let r = s
        .post(&chef, "/import/folder")
        .form(&[("name", "export.zip")])
        .send()
        .await
        .unwrap();
    assert!(r.status().is_redirection());
    let job = s.wait_for_import().await;
    assert_eq!((job.posts_seen, job.new_posts, job.known), (3, 0, 3));
    let r = s
        .post(&chef, "/import/folder")
        .form(&[("name", "../dished.db")])
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
    assert_eq!(db::imports::counts(&s.state.db).await.unwrap().pending, 3);

    // Connect Claude.
    let token = oauth_login(&s, &chef, &guest).await;
    let (st, init) = mcp(
        &s,
        &token,
        1,
        "initialize",
        json!({ "protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": { "name": "test", "version": "1" } }),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{init}");
    assert!(
        init["result"]["instructions"]
            .as_str()
            .unwrap()
            .contains("submit_recipe_drafts")
    );
    let (_, list) = mcp(&s, &token, 2, "tools/list", json!({})).await;
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    for n in [
        "get_import_instructions",
        "get_pending_posts",
        "submit_recipe_drafts",
    ] {
        assert!(names.contains(&n), "{names:?}");
    }

    let info = tool_json(&call(&s, &token, "get_import_instructions", json!({})).await);
    assert_eq!(info["pending_posts"], 3);
    assert!(
        info["units"]
            .as_array()
            .unwrap()
            .iter()
            .any(|u| u["code"] == "tbsp")
    );
    assert!(info["pantry"].as_array().unwrap().contains(&json!("Salz")));

    // A batch of two; asking again returns the same batch.
    let batch = tool_json(&call(&s, &token, "get_pending_posts", json!({ "limit": 2 })).await);
    let again = tool_json(&call(&s, &token, "get_pending_posts", json!({ "limit": 5 })).await);
    assert_eq!(batch, again);
    assert_eq!(batch["remaining_after_batch"], 1);
    let batch_id = batch["batch_id"].as_str().unwrap().to_string();
    let posts = batch["posts"].as_array().unwrap();
    assert_eq!(posts.len(), 2);
    assert_eq!(posts[0]["caption"], SPAETZLE, "mojibake repaired");
    assert_eq!(posts[0]["photos"], 1);
    assert_eq!(posts[1]["caption"], "Urlaub am Meer ☀️");
    assert_eq!(
        (posts[1]["photos"].clone(), posts[1]["videos"].clone()),
        (json!(2), json!(1))
    );
    let (p1, p2) = (posts[0]["post_id"].clone(), posts[1]["post_id"].clone());

    // A submission with a problem is rejected as a whole.
    let r = call(
        &s,
        &token,
        "submit_recipe_drafts",
        json!({ "batch_id": batch_id, "results": [
            { "post_id": p1, "is_recipe": true,
              "recipe": draft("Käsespätzle", json!([{ "quantity": 400, "unit": "g", "name": "Mehl" }])) }
        ] }),
    )
    .await;
    assert_eq!(r["result"]["isError"], json!(true), "{r}");
    assert!(r.to_string().contains("missing post_ids"), "{r}");
    assert_eq!(db::imports::counts(&s.state.db).await.unwrap().pending, 3);

    let results = json!({ "batch_id": batch_id, "results": [
        { "post_id": p1, "is_recipe": true, "recipe": {
            "title": "Käsespätzle", "servings": 4, "tags": ["spätzle", "vegetarisch"],
            "ingredients": [
                { "quantity": 400, "unit": "g", "name": "Mehl" },
                { "quantity": 4, "unit": "none", "name": "Eier" },
                { "quantity": 200, "unit": "g", "name": "Bergkäse" },
                { "quantity": 2, "name": "Zwiebeln" },
                { "name": "Salz" }
            ],
            "steps": ["Teig schlagen.", "Spätzle schaben.", "Mit Käse schichten."] } },
        { "post_id": p2, "is_recipe": false, "reason": "Urlaubsfoto" }
    ] });
    let out = tool_json(&call(&s, &token, "submit_recipe_drafts", results.clone()).await);
    assert_eq!(out["status"], "submitted");
    assert_eq!(
        (out["drafts_created"].clone(), out["not_recipes"].clone()),
        (json!(1), json!(1))
    );
    assert_eq!(out["remaining_after_batch"], 1);
    assert!(
        out["review_url"]
            .as_str()
            .unwrap()
            .ends_with("/import/review")
    );
    // Repeating it changes nothing.
    let out2 = tool_json(&call(&s, &token, "submit_recipe_drafts", results).await);
    assert_eq!(out2["status"], "already_submitted");
    assert_eq!(out2["drafts_created"], 1);
    assert_eq!(db::recipes::count(&s.state.db, true).await.unwrap(), 2);

    // The holiday photos stay with the post: it can still become a draft.
    let files = || std::fs::read_dir(s.env.cfg.image_dir()).unwrap().count();
    assert_eq!(files(), 1 + 2 + 1 + 1, "spaetzle, beach, pasta, thumbs dir");

    // Next batch: the pasta post.
    let batch = tool_json(&call(&s, &token, "get_pending_posts", json!({})).await);
    assert_ne!(batch["batch_id"].as_str().unwrap(), batch_id);
    let p3 = batch["posts"][0]["post_id"].clone();
    let out = tool_json(
        &call(
            &s,
            &token,
            "submit_recipe_drafts",
            json!({ "batch_id": batch["batch_id"], "results": [
                { "post_id": p3, "is_recipe": true, "recipe": draft("Cremige Pasta al limone",
                  json!([{ "quantity": 250, "unit": "g", "name": "Spaghetti" }])) }
            ] }),
        )
        .await,
    );
    assert_eq!(out["remaining_after_batch"], 0);
    assert_eq!(out["drafts_waiting_for_review"], 2);
    let none = tool_json(&call(&s, &token, "get_pending_posts", json!({})).await);
    assert_eq!(none["batch_id"], Value::Null);

    // Drafts are hidden from guests.
    let html = s
        .get(&guest, "/recipes")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(!html.contains("Käsespätzle"));

    // Review: the pasta draft is offered for merging with the existing recipe.
    let html = s
        .get(&chef, "/import/review")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(html.contains("Käsespätzle") && html.contains("Cremige Pasta al limone"));
    assert!(
        html.contains(&format!("name=\"target\" value=\"{existing}\"")),
        "{html}"
    );
    let drafts = db::imports::review_list(&s.state.db, 10).await.unwrap();
    let (spaetzle, pasta) = (drafts[0].recipe_id, drafts[1].recipe_id);

    let r = s
        .post(&chef, &format!("/import/review/{spaetzle}/approve"))
        .header("HX-Request", "true")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let full = db::recipes::full(&s.state.db, spaetzle)
        .await
        .unwrap()
        .unwrap();
    assert!(!full.recipe.is_draft());
    assert_eq!(full.images.len(), 1);
    assert_eq!(full.recipe.servings, 4);
    assert_eq!(full.recipe.source, "instagram");

    let r = s
        .post(&chef, &format!("/import/review/{pasta}/merge"))
        .form(&[("target", existing.to_string().as_str())])
        .send()
        .await
        .unwrap();
    assert!(r.status().is_redirection());
    assert!(
        db::recipes::get(&s.state.db, pasta)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        db::recipes::images(&s.state.db, existing)
            .await
            .unwrap()
            .len(),
        1
    );

    let c = db::imports::counts(&s.state.db).await.unwrap();
    assert_eq!(
        (c.approved, c.merged, c.not_recipe, c.pending, c.drafted),
        (1, 1, 1, 0, 0)
    );
    let html = s
        .get(&guest, "/recipes")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(html.contains("Käsespätzle"));

    // Skipped posts: the holiday post becomes a draft by hand.
    let p2 = p2.as_i64().unwrap();
    let r = s.get(&guest, "/import/skipped").send().await.unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    let html = s
        .get(&chef, "/import")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(html.contains("href=\"/import/skipped\""));
    let html = s
        .get(&chef, "/import/skipped")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(
        html.contains("Urlaub am Meer") && html.contains("Assistant: Urlaubsfoto"),
        "{html}"
    );
    assert!(html.contains("2 photos") && html.contains("Not a recipe"));
    let r = s
        .post(&chef, &format!("/import/skipped/{p2}/draft"))
        .send()
        .await
        .unwrap();
    let loc = r.headers()[header::LOCATION].to_str().unwrap().to_string();
    assert!(loc.contains("/edit?ok="), "{loc}");
    let rid: i64 = loc
        .trim_start_matches("/recipes/")
        .split('/')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let full = db::recipes::full(&s.state.db, rid).await.unwrap().unwrap();
    assert!(full.recipe.is_draft());
    assert_eq!(full.recipe.title, "Urlaub am Meer");
    assert_eq!(full.recipe.description, "Urlaub am Meer ☀️");
    assert_eq!(full.recipe.source, "instagram");
    assert_eq!(full.images.len(), 2);
    let r = s.get(&chef, &loc).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert!(
        db::imports::review_list(&s.state.db, 10)
            .await
            .unwrap()
            .iter()
            .any(|d| d.recipe_id == rid)
    );
    let r = s
        .post(&chef, &format!("/import/skipped/{p2}/draft"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NOT_FOUND, "only once");

    // Discarded again: the photos go back to the post, the files stay.
    let r = s
        .post(&chef, &format!("/import/review/{rid}/skip"))
        .header("HX-Request", "true")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(files(), 5);
    let post = db::imports::skipped_post(&s.state.db, p2)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((post.status.as_str(), post.photos), ("skipped", 2));

    // dished before 0.4.0 removed the photos of skipped posts: importing the
    // export again brings them back.
    let gone: Vec<(String, String)> =
        sqlx::query_as("DELETE FROM import_post_images WHERE post_id = ? RETURNING file, thumb")
            .bind(p2)
            .fetch_all(&s.state.db)
            .await
            .unwrap();
    let gone: Vec<_> = gone
        .into_iter()
        .map(|(file, thumb)| dished::images::Stored { file, thumb })
        .collect();
    s.state.images.remove(&gone).await;
    assert_eq!(files(), 3);
    let reimport = || async {
        let r = s
            .post(&chef, "/import/folder")
            .form(&[("name", "export.zip")])
            .send()
            .await
            .unwrap();
        assert!(r.status().is_redirection());
        s.wait_for_import().await
    };
    let job = reimport().await;
    assert_eq!(
        (job.new_posts, job.known, job.restored),
        (0, 3, 1),
        "{job:?}"
    );
    assert_eq!(files(), 5);
    let html = s
        .get(&chef, "/import/status")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(
        html.contains("Photos restored for 1 skipped post."),
        "{html}"
    );

    // Deleted for good: the photos go and the post does not come back.
    let r = s
        .post(&chef, &format!("/import/skipped/{p2}/delete"))
        .header("HX-Request", "true")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(files(), 3);
    assert_eq!(db::imports::skipped_count(&s.state.db).await.unwrap(), 0);
    let job = reimport().await;
    assert_eq!((job.new_posts, job.restored), (0, 0));
    assert_eq!(db::imports::skipped_count(&s.state.db).await.unwrap(), 0);
    assert_eq!(files(), 3);
    let r = s
        .post(&chef, &format!("/import/skipped/{p2}/delete"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NOT_FOUND);

    // The connection shows in the settings and ends with the chef's role.
    let html = s
        .get(&chef, "/settings")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(html.contains("Claude") && html.contains("/mcp"));

    // Deleting an imported recipe takes its post out of the counts.
    let before = db::imports::counts(&s.state.db).await.unwrap().approved;
    let r = s
        .post(&chef, &format!("/recipes/{spaetzle}/delete"))
        .send()
        .await
        .unwrap();
    assert!(r.status().is_redirection());
    let c = db::imports::counts(&s.state.db).await.unwrap();
    assert_eq!(c.approved, before - 1);

    let chef_id = db::users::by_username(&s.state.db, "chef")
        .await
        .unwrap()
        .unwrap()
        .id;
    db::users::set_role(&s.state.db, chef_id, Role::Guest)
        .await
        .unwrap();
    let (st, _) = mcp(&s, &token, 9, "tools/list", json!({})).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn static_token_and_review_skip() {
    let token = "t".repeat(40);
    let s = start(Some(&token)).await;
    let chef = s.env.chef().await;
    let (st, _) = mcp(&s, &"x".repeat(40), 1, "tools/list", json!({})).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);

    std::fs::create_dir_all(s.env.cfg.import_dir()).unwrap();
    std::fs::write(s.env.cfg.import_dir().join("export.zip"), export_zip()).unwrap();
    s.post(&chef, "/import/folder")
        .form(&[("name", "export.zip")])
        .send()
        .await
        .unwrap();
    s.wait_for_import().await;

    let batch = tool_json(&call(&s, &token, "get_pending_posts", json!({ "limit": 1 })).await);
    let out = tool_json(
        &call(
            &s,
            &token,
            "submit_recipe_drafts",
            json!({ "batch_id": batch["batch_id"], "results": [
                { "post_id": batch["posts"][0]["post_id"], "is_recipe": true,
                  "recipe": draft("Spätzle", json!([{ "quantity": 400, "unit": "g", "name": "Mehl" }])) }
            ] }),
        )
        .await,
    );
    assert_eq!(out["drafts_created"], 1);
    let draft_id = db::imports::review_list(&s.state.db, 10).await.unwrap()[0].recipe_id;
    let r = s
        .post(&chef, &format!("/import/review/{draft_id}/skip"))
        .send()
        .await
        .unwrap();
    assert!(r.status().is_redirection());
    assert!(
        db::recipes::get(&s.state.db, draft_id)
            .await
            .unwrap()
            .is_none()
    );
    let c = db::imports::counts(&s.state.db).await.unwrap();
    assert_eq!((c.skipped, c.pending), (1, 2));

    // A reimport does not bring the discarded post back.
    s.post(&chef, "/import/folder")
        .form(&[("name", "export.zip")])
        .send()
        .await
        .unwrap();
    let job = s.wait_for_import().await;
    assert_eq!(job.new_posts, 0);
}

#[tokio::test]
async fn broken_exports_are_reported() {
    let s = start(None).await;
    let chef = s.env.chef().await;
    let dir = s.env.cfg.import_dir();
    std::fs::create_dir_all(dir.join("html-export")).unwrap();
    std::fs::write(dir.join("html-export/posts_1.html"), "<html>").unwrap();
    std::fs::write(dir.join("broken.zip"), "no zip").unwrap();

    s.post(&chef, "/import/folder")
        .form(&[("name", "html-export")])
        .send()
        .await
        .unwrap();
    let job = s.wait_for_import().await;
    assert_eq!(job.failure, Some(dished::import::Failure::NoPosts));
    let html = s
        .get(&chef, "/import")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(html.contains("JSON"), "the hint about the JSON format");

    s.post(&chef, "/import/folder")
        .form(&[("name", "broken.zip")])
        .send()
        .await
        .unwrap();
    let job = s.wait_for_import().await;
    assert!(matches!(
        job.failure,
        Some(dished::import::Failure::Unreadable(_))
    ));
}

#[tokio::test]
async fn mcp_week_planning() {
    use dished::db::recipes::{Ingredient, Origin, RecipeInput, Status};
    let token = "p".repeat(40);
    let s = start(Some(&token)).await;
    let chef = s.env.chef().await;
    let db = &s.state.db;
    let mk = |title: &'static str, status: Status| RecipeInput {
        title: title.into(),
        description: String::new(),
        servings: 2,
        tags: vec!["pasta".into()],
        status: Some(status),
        ingredients: vec![Ingredient {
            quantity: Some(100.0),
            unit: dished::units::Unit::G,
            name: "Nudeln".into(),
            note: String::new(),
            category: dished::units::Category::DryGoods,
            is_staple: false,
        }],
        steps: vec![],
    };
    let a = db::recipes::create(db, &mk("Carbonara", Status::Published), &Origin::default())
        .await
        .unwrap();
    let b = db::recipes::create(db, &mk("Lasagne", Status::Published), &Origin::default())
        .await
        .unwrap();
    let draft = db::recipes::create(db, &mk("Entwurf", Status::Draft), &Origin::default())
        .await
        .unwrap();
    let hash = dished::auth::hash_password("password-123").await.unwrap();
    let anna = db::users::create(db, "anna", "Anna", &hash, dished::db::users::Role::Guest)
        .await
        .unwrap();
    db::plan::wish(db, b, anna).await.unwrap();

    let mon = dished::planning::monday(dished::web::views::today()) + chrono::Duration::days(7);
    let d = |i: i64| {
        (mon + chrono::Duration::days(i))
            .format("%Y-%m-%d")
            .to_string()
    };
    db::plan::add(db, mon, a, None, None).await.unwrap();

    let ctx = tool_json(&call(&s, &token, "get_planning_context", json!({ "week": d(3) })).await);
    assert_eq!(ctx["week"], d(0));
    assert_eq!(ctx["days"].as_array().unwrap().len(), 7);
    assert_eq!(ctx["days"][0]["meals"][0]["title"], "Carbonara");
    assert_eq!(ctx["free_days"].as_array().unwrap().len(), 6);
    assert_eq!(ctx["open_wishes"][0]["wished_by"], json!(["Anna"]));
    let recs = ctx["recommendations"].as_array().unwrap();
    assert_eq!(
        recs.len(),
        1,
        "planned and draft recipes are left out: {recs:?}"
    );
    assert_eq!(recs[0]["title"], "Lasagne");
    assert!(recs[0]["reasons"][0].as_str().unwrap().contains("Anna"));

    // Everything wrong at once: rejected, nothing stored.
    let r = call(
        &s,
        &token,
        "propose_week_plan",
        json!({ "week": d(0), "entries": [
            { "day": d(7), "recipe_id": b, "reason": "x" },
            { "day": d(1), "recipe_id": draft },
            { "day": d(2), "recipe_id": 9999, "servings": 99 },
            { "day": d(2), "recipe_id": b },
        ] }),
    )
    .await;
    assert_eq!(r["result"]["isError"], json!(true), "{r}");
    let msg = r.to_string();
    for part in [
        "is not in the week",
        "is a draft",
        "does not exist",
        "between 1 and 50",
        "only one dinner per day",
    ] {
        assert!(msg.contains(part), "{part}: {msg}");
    }
    assert!(db::plan::open_proposal(db, mon).await.unwrap().is_none());

    let out = tool_json(
        &call(
            &s,
            &token,
            "propose_week_plan",
            json!({ "week": d(0), "note": "Anna wollte Lasagne", "entries": [
                { "day": d(2), "recipe_id": b, "reason": "Annas Wunsch" },
                { "day": d(0), "recipe_id": b, "servings": 4 },
            ] }),
        )
        .await,
    );
    assert_eq!(out["meals"], 2);
    assert_eq!(out["days_already_planned"], json!([d(0)]));
    let url = out["review_url"].as_str().unwrap().to_string();
    assert!(url.starts_with(&format!("{}/plan/proposals/", s.base)));
    let ctx = tool_json(&call(&s, &token, "get_planning_context", json!({ "week": d(0) })).await);
    assert_eq!(ctx["open_proposal"]["meals"], 2);

    // The chef accepts it in the UI.
    let path = url.trim_start_matches(&s.base).to_string();
    let r = s
        .post(&chef, &format!("{path}/accept"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    let entries = db::plan::entries(db, mon, mon + chrono::Duration::days(6))
        .await
        .unwrap();
    assert_eq!(entries.len(), 2);
    assert!(
        entries
            .iter()
            .any(|e| e.day == d(2) && e.title == "Lasagne")
    );
    assert!(
        db::plan::open_wishes(db).await.unwrap().is_empty(),
        "wish fulfilled"
    );
}
