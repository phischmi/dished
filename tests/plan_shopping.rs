//! End-to-end tests of the week plan, wishes, plan proposals and the
//! shopping list through the router.

mod common;

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use chrono::{Duration, NaiveDate};
use common::{body, get, location, post_form};
use dished::{
    db::{
        self,
        plan::ProposedEntry,
        recipes::{Ingredient, Origin, RecipeInput, Status},
        shopping::ItemRow,
    },
    planning::monday,
    units::{Category, Unit},
    web::views::today,
};
use tower::ServiceExt;

type Ing<'a> = (Option<f64>, Unit, &'a str, Category, bool);

async fn recipe(db: &db::Db, title: &str, servings: i64, status: Status, ings: &[Ing<'_>]) -> i64 {
    db::recipes::create(
        db,
        &RecipeInput {
            title: title.into(),
            description: String::new(),
            servings,
            tags: vec!["test".into()],
            status: Some(status),
            ingredients: ings
                .iter()
                .map(|(q, u, n, c, s)| Ingredient {
                    quantity: *q,
                    unit: *u,
                    name: (*n).into(),
                    note: String::new(),
                    category: *c,
                    is_staple: *s,
                })
                .collect(),
            steps: vec![],
        },
        &Origin::default(),
    )
    .await
    .unwrap()
}

fn next_monday() -> NaiveDate {
    monday(today()) + Duration::days(7)
}

fn ymd(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

async fn bolognese(db: &db::Db) -> i64 {
    recipe(
        db,
        "Bolognese",
        2,
        Status::Published,
        &[
            (
                Some(250.0),
                Unit::G,
                "Hackfleisch",
                Category::MeatFish,
                false,
            ),
            (Some(1.0), Unit::None, "Zwiebel", Category::Produce, false),
            (None, Unit::None, "Salz", Category::Spices, true),
        ],
    )
    .await
}

async fn chili(db: &db::Db) -> i64 {
    recipe(
        db,
        "Chili",
        4,
        Status::Published,
        &[
            (
                Some(0.5),
                Unit::Kg,
                "Hackfleisch",
                Category::MeatFish,
                false,
            ),
            (Some(2.0), Unit::None, "Zwiebel", Category::Produce, false),
            (
                Some(1.0),
                Unit::Can,
                "Kidneybohnen",
                Category::DryGoods,
                false,
            ),
        ],
    )
    .await
}

fn find<'a>(items: &'a [ItemRow], name: &str) -> &'a ItemRow {
    items
        .iter()
        .find(|i| i.name == name)
        .unwrap_or_else(|| panic!("{name} missing in {items:?}"))
}

/// Grams, whatever unit the line ended up in.
fn grams(i: &ItemRow) -> f64 {
    let q = i.quantity.unwrap();
    match i.unit.as_str() {
        "kg" => q * 1000.0,
        "g" => q,
        u => panic!("unexpected unit {u}"),
    }
}

#[tokio::test]
async fn plan_wishes_and_proposals() {
    let t = common::setup().await;
    let app = t.app();
    let chef = t.chef().await;
    let guest = t.guest().await;
    let a = bolognese(&t.db).await;
    let b = chili(&t.db).await;
    let draft = recipe(&t.db, "Geheim", 2, Status::Draft, &[]).await;
    let mon = next_monday();
    let week = format!("/plan?week={}", ymd(mon));

    // The start page is the plan.
    assert_eq!(location(&get(&app, &chef, "/").await), "/plan");

    // A guest wishes a recipe; everyone sees it on the plan page.
    let resp = post_form(&app, &guest, &format!("/recipes/{a}/wish"), &[]).await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let html = body(get(&app, &chef, &week).await).await;
    assert!(html.contains("Wished by guest"), "{html}");
    let html = body(get(&app, &guest, &format!("/recipes/{a}")).await).await;
    assert!(html.contains("Withdraw my wish"));
    assert!(html.contains("Never cooked yet"));
    assert!(!html.contains("Add to plan"), "guests do not plan");
    assert!(
        body(get(&app, &chef, &format!("/recipes/{a}")).await)
            .await
            .contains("Add to plan")
    );

    // The chef plans it: the wish is fulfilled.
    let resp = post_form(
        &app,
        &chef,
        "/plan",
        &[
            ("day", &ymd(mon)),
            ("recipe_id", &a.to_string()),
            ("servings", "3"),
            ("back", ""),
        ],
    )
    .await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert!(location(&resp).starts_with(&format!("{week}&ok=")));
    assert!(db::plan::open_wishes(&t.db).await.unwrap().is_empty());
    let entries = db::plan::entries(&t.db, mon, mon + Duration::days(6))
        .await
        .unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].servings, Some(3));
    let html = body(get(&app, &guest, &week).await).await;
    assert!(
        html.contains("Bolognese") && html.contains("3 servings"),
        "{html}"
    );
    let html = body(get(&app, &guest, &format!("/recipes/{a}")).await).await;
    assert!(html.contains("Planned: "), "{html}");

    // Drafts cannot be planned.
    let resp = post_form(
        &app,
        &chef,
        "/plan",
        &[("day", &ymd(mon)), ("recipe_id", &draft.to_string())],
    )
    .await;
    assert!(location(&resp).contains("err="));

    // The add page lists suggestions with their reasons.
    let html = body(get(&app, &chef, &format!("/plan/add?day={}", ymd(mon))).await).await;
    assert!(
        html.contains("Chili") && html.contains("never cooked yet"),
        "{html}"
    );
    assert!(!html.contains("Geheim"));

    // Guests see the plan but change nothing.
    assert_eq!(get(&app, &guest, &week).await.status(), StatusCode::OK);
    for path in [
        format!("/plan/add?day={}", ymd(mon)),
        "/plan/proposals/1".into(),
    ] {
        assert_eq!(
            get(&app, &guest, &path).await.status(),
            StatusCode::FORBIDDEN,
            "{path}"
        );
    }
    for path in [
        "/plan".to_string(),
        format!("/plan/{}/delete", entries[0].id),
        "/plan/proposals/1/accept".into(),
        "/plan/proposals/1/reject".into(),
        "/shopping/generate".into(),
    ] {
        let resp = post_form(&app, &guest, &path, &[("day", "x")]).await;
        assert_eq!(resp.status(), StatusCode::FORBIDDEN, "{path}");
    }

    // A proposal: Monday is taken meanwhile, so only Tuesday is added.
    let entry = |day: NaiveDate| ProposedEntry {
        day,
        recipe_id: b,
        servings: None,
        reason: "lange nicht gekocht".into(),
    };
    let pid = db::plan::propose(
        &t.db,
        mon,
        &[entry(mon), entry(mon + Duration::days(1))],
        "Eine ruhige Woche",
    )
    .await
    .unwrap();
    let html = body(get(&app, &chef, &week).await).await;
    assert!(html.contains(&format!("/plan/proposals/{pid}")));
    let html = body(get(&app, &chef, &format!("/plan/proposals/{pid}")).await).await;
    assert!(html.contains("Already planned: Bolognese"), "{html}");
    assert!(html.contains("lange nicht gekocht") && html.contains("Eine ruhige Woche"));
    let resp = post_form(&app, &chef, &format!("/plan/proposals/{pid}/accept"), &[]).await;
    assert!(location(&resp).contains("1+skipped"), "{}", location(&resp));
    assert_eq!(
        db::plan::entries(&t.db, mon, mon + Duration::days(6))
            .await
            .unwrap()
            .len(),
        2
    );
    let resp = post_form(&app, &chef, &format!("/plan/proposals/{pid}/accept"), &[]).await;
    assert!(location(&resp).contains("err="), "decided only once");

    // Removing.
    let resp = post_form(&app, &chef, &format!("/plan/{}/delete", entries[0].id), &[]).await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        db::plan::entries(&t.db, mon, mon + Duration::days(6))
            .await
            .unwrap()
            .len(),
        1
    );

    // Withdrawing a wish.
    post_form(&app, &guest, &format!("/recipes/{b}/wish"), &[]).await;
    assert_eq!(db::plan::open_wishes(&t.db).await.unwrap().len(), 1);
    post_form(&app, &guest, &format!("/recipes/{b}/unwish"), &[]).await;
    assert!(db::plan::open_wishes(&t.db).await.unwrap().is_empty());
}

#[tokio::test]
async fn shopping_list_from_plan() {
    let t = common::setup().await;
    let app = t.app();
    let chef = t.chef().await;
    let guest = t.guest().await;
    let a = bolognese(&t.db).await;
    let b = chili(&t.db).await;
    let mon = next_monday();
    db::plan::add(&t.db, mon, a, Some(4), None).await.unwrap();
    db::plan::add(&t.db, mon + Duration::days(1), b, Some(4), None)
        .await
        .unwrap();

    let resp = post_form(&app, &chef, "/shopping/generate", &[("week", &ymd(mon))]).await;
    assert!(location(&resp).contains("ok="), "{}", location(&resp));
    let items = db::shopping::list(&t.db).await.unwrap();
    // 250 g × 2 + 0.5 kg = 1 kg, one line.
    assert_eq!(items.iter().filter(|i| i.name == "Hackfleisch").count(), 1);
    assert_eq!(grams(find(&items, "Hackfleisch")), 1000.0);
    assert_eq!(find(&items, "Zwiebel").quantity, Some(4.0));
    assert!(find(&items, "Salz").is_staple);
    let src = &find(&items, "Hackfleisch").sources;
    assert!(src.contains("Bolognese") && src.contains("Chili"), "{src}");

    // Guests add items by hand and tick things off.
    let resp = post_form(
        &app,
        &guest,
        "/shopping",
        &[("text", "2 l Milch\nKaffee\n\n")],
    )
    .await;
    assert!(location(&resp).contains("ok="));
    let items = db::shopping::list(&t.db).await.unwrap();
    let milk = find(&items, "Milch");
    assert!(milk.manual());
    assert_eq!((milk.quantity, milk.unit.as_str()), (Some(2.0), "l"));
    let (milk, onion) = (milk.id, find(&items, "Zwiebel").id);
    for id in [milk, onion] {
        let resp = post_form(&app, &guest, &format!("/shopping/{id}/toggle"), &[]).await;
        assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    }
    // htmx gets the item back.
    let resp = app
        .clone()
        .oneshot(
            Request::post(format!("/shopping/{milk}/toggle"))
                .header(header::COOKIE, &guest.0)
                .header("sec-fetch-site", "same-origin")
                .header("hx-request", "true")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let html = body(resp).await;
    assert!(html.contains(&format!("id=\"item-{milk}\"")) && !html.contains("checked\""));
    post_form(&app, &guest, &format!("/shopping/{milk}/toggle"), &[]).await;

    // Another meal: the list is made again, manual items and ticks stay.
    db::plan::add(&t.db, mon + Duration::days(2), a, None, None)
        .await
        .unwrap();
    post_form(&app, &chef, "/shopping/generate", &[("week", &ymd(mon))]).await;
    let items = db::shopping::list(&t.db).await.unwrap();
    assert!(find(&items, "Milch").checked);
    assert!(
        find(&items, "Zwiebel").checked,
        "ticks survive regenerating"
    );
    assert!(find(&items, "Zwiebel").quantity.unwrap() > 4.0);
    assert!(grams(find(&items, "Hackfleisch")) > 1000.0);
    assert!(!find(&items, "Kaffee").checked);

    // The page groups by section and folds the pantry.
    let html = body(get(&app, &guest, "/shopping").await).await;
    assert!(
        html.contains("Meat &#38; fish") && html.contains("Check your pantry"),
        "{html}"
    );
    assert!(html.contains("sse-connect=\"/shopping/events\""));
    assert!(
        !html.contains("/shopping/generate"),
        "guests do not generate"
    );
    assert_eq!(
        get(&app, &guest, "/shopping/list").await.status(),
        StatusCode::OK
    );
    let resp = get(&app, &guest, "/shopping/events").await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(
        resp.headers()[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/event-stream")
    );

    // Clearing removes ticked manual items only; generated ones cannot be deleted.
    post_form(&app, &guest, "/shopping/clear", &[]).await;
    let items = db::shopping::list(&t.db).await.unwrap();
    assert!(items.iter().all(|i| i.name != "Milch"));
    assert!(items.iter().any(|i| i.name == "Zwiebel"));
    let resp = post_form(&app, &guest, &format!("/shopping/{onion}/delete"), &[]).await;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    let coffee = find(&items, "Kaffee").id;
    let resp = post_form(&app, &guest, &format!("/shopping/{coffee}/delete"), &[]).await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);

    // An empty week says so.
    let resp = post_form(
        &app,
        &chef,
        "/shopping/generate",
        &[("week", &ymd(mon + Duration::days(21)))],
    )
    .await;
    assert!(location(&resp).contains("err="));
}
