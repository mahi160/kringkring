use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
    response::Response,
};
use tower::ServiceExt;

const MENU: &str = "/employee/menu";

async fn call(app: &Router, method: Method, uri: &str, cookie: &str, form: &str) -> Response {
    app.clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(uri)
                .header(header::HOST, "kringkring.local")
                .header(header::ORIGIN, "https://kringkring.local")
                .header(header::COOKIE, cookie)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(form.to_owned()))
                .unwrap(),
        )
        .await
        .unwrap()
}

async fn session(app: &Router, user: &str, pin: &str) -> String {
    let response = call(
        app,
        Method::POST,
        "/login",
        "",
        &format!("username={user}&pin={pin}"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let cookie = response.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    format!("{cookie}; kringkring_language=en")
}

async fn send(app: &Router, cookie: &str, form: &str) -> Response {
    call(app, Method::POST, MENU, cookie, form).await
}

async fn html(response: Response) -> String {
    String::from_utf8(
        to_bytes(response.into_body(), 100_000)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap()
}

#[tokio::test]
async fn two_tap_ordering_saves_default_and_changed_choices_and_enforces_open_limit() {
    let temp = tempfile::tempdir().unwrap();
    let db = crate::db::initialize(temp.path()).unwrap();
    crate::users::init_admin(&db, "operator", "0123").unwrap();
    let connection = crate::users::connect(&db).unwrap();
    connection
        .execute_batch(
            "INSERT INTO locations (id, name_en, name_bn, sort_order) VALUES
            (1, 'Kitchen', '', 10), (2, 'Boardroom', '', 20);
         UPDATE users SET default_location_id = 1 WHERE username = 'operator';
         INSERT INTO users (username, role, pin_hash)
         SELECT 'staff', 'staff', pin_hash FROM users WHERE username = 'operator';",
        )
        .unwrap();
    let app = crate::web::router(db);
    let cookie = session(&app, "operator", "0123").await;
    session(&app, "staff", "0123").await;

    let selected = call(&app, Method::GET, "/employee/menu?item_id=1", &cookie, "").await;
    assert_eq!(selected.status(), StatusCode::OK);
    assert!(
        html(selected)
            .await
            .contains("name=\"location_id\" value=\"1\" required checked")
    );
    let response = send(&app, &cookie, "item_id=1&location_id=1").await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        response.headers()[header::LOCATION],
        "/employee/menu#requests"
    );

    assert_eq!(
        send(&app, &cookie, "item_id=5&location_id=2&modifiers=1")
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        send(&app, &cookie, "custom_text=%20&location_id=1")
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let too_long = format!("custom_text={}&location_id=1", "x".repeat(81));
    assert_eq!(
        send(&app, &cookie, &too_long).await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );

    let choices = send(
        &app,
        &cookie,
        "item_id=1&location_id=2&modifiers=1&modifiers=2",
    );
    let custom = send(&app, &cookie, "custom_text=Lemon+water&location_id=1");
    let duplicate_slot = send(&app, &cookie, "item_id=5&location_id=2");
    let (choices, custom, duplicate_slot) = tokio::join!(choices, custom, duplicate_slot);
    let statuses = [choices.status(), custom.status(), duplicate_slot.status()];
    assert_eq!(
        statuses
            .iter()
            .filter(|&&status| status == StatusCode::SEE_OTHER)
            .count(),
        2
    );
    assert_eq!(
        statuses
            .iter()
            .filter(|&&status| status == StatusCode::CONFLICT)
            .count(),
        1
    );
    let rows: Vec<(i64, Option<String>, i64)> = connection
        .prepare("SELECT id, custom_text, location_id FROM requests ORDER BY id")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].2, 1);
    let response = send(&app, &cookie, "item_id=1&location_id=1").await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert!(
        html(response)
            .await
            .contains("You already have three open requests.")
    );

    connection
        .execute(
            "UPDATE requests SET status = 'accepted', accepted_by = 2 WHERE id = 1",
            [],
        )
        .unwrap();
    let menu = call(&app, Method::GET, "/employee/menu", &cookie, "").await;
    assert!(html(menu).await.contains("Accepted by staff"));
    assert_eq!(
        send(&app, &cookie, "item_id=1&location_id=1")
            .await
            .status(),
        StatusCode::CONFLICT
    );
    connection
        .execute("UPDATE requests SET status = 'done' WHERE id = 1", [])
        .unwrap();
    assert_eq!(
        send(
            &app,
            &cookie,
            "item_id=1&location_id=2&modifiers=1&modifiers=2"
        )
        .await
        .status(),
        StatusCode::SEE_OTHER
    );

    connection
        .execute("UPDATE requests SET status = 'done' WHERE id = 2", [])
        .unwrap();
    assert_eq!(
        send(&app, &cookie, "custom_text=Lemon+water&location_id=1")
            .await
            .status(),
        StatusCode::SEE_OTHER
    );
    let page = html(call(&app, Method::GET, MENU, &cookie, "").await).await;
    for text in [
        "Lemon water",
        "Boardroom",
        "Kitchen",
        "Sugar",
        "Milk",
        "Pending",
    ] {
        assert!(page.contains(text));
    }
    connection
        .execute("UPDATE locations SET active = 0 WHERE id = 2", [])
        .unwrap();
    let page = html(call(&app, Method::GET, MENU, &cookie, "").await).await;
    assert!(
        page.contains("Boardroom"),
        "existing requests retain deactivated locations"
    );
}

#[tokio::test]
async fn employees_hide_items_from_their_own_menu() {
    let temp = tempfile::tempdir().unwrap();
    let db = crate::db::initialize(temp.path()).unwrap();
    crate::users::init_admin(&db, "operator", "0123").unwrap();
    crate::users::connect(&db)
        .unwrap()
        .execute_batch(
            "INSERT INTO users (username, role, pin_hash)
             SELECT 'other', 'employee', pin_hash FROM users WHERE username = 'operator';",
        )
        .unwrap();
    let app = crate::web::router(db);
    let cookie = session(&app, "operator", "0123").await;
    let other = session(&app, "other", "0123").await;
    let tile = |id: i64| format!("href=\"/employee/menu?item_id={id}#compose\"");
    let menu = |cookie: String| {
        let app = app.clone();
        async move { html(call(&app, Method::GET, "/employee/menu", &cookie, "").await).await }
    };

    let saved = call(
        &app,
        Method::POST,
        "/account/menu",
        &cookie,
        "shown=1&shown=5",
    )
    .await;
    assert_eq!(saved.status(), StatusCode::SEE_OTHER);
    let mine = menu(cookie.clone()).await;
    assert!(mine.contains(&tile(1)) && mine.contains(&tile(5)));
    assert!(!mine.contains(&tile(3)));
    let theirs = menu(other).await;
    assert!([1, 3, 5].into_iter().all(|id| theirs.contains(&tile(id))));

    let account = html(call(&app, Method::GET, "/account", &cookie, "").await).await;
    assert!(account.contains("name=\"shown\" value=\"1\" checked"));
    assert!(account.contains("name=\"shown\" value=\"3\">"));

    call(
        &app,
        Method::POST,
        "/account/menu",
        &cookie,
        "shown=1&shown=3&shown=5",
    )
    .await;
    let mine = menu(cookie).await;
    assert!([1, 3, 5].into_iter().all(|id| mine.contains(&tile(id))));
}

#[tokio::test]
async fn grouped_order_and_personal_preset_remain_one_request() {
    let temp = tempfile::tempdir().unwrap();
    let db = crate::db::initialize(temp.path()).unwrap();
    crate::users::init_admin(&db, "operator", "0123").unwrap();
    let conn = crate::users::connect(&db).unwrap();
    conn.execute_batch(
        "INSERT INTO locations (id, name_en, name_bn, sort_order) VALUES (1, 'Kitchen', '', 10);
         INSERT INTO users (username, role, pin_hash)
         SELECT 'staff', 'staff', pin_hash FROM users WHERE username = 'operator';
         INSERT INTO users (username, role, pin_hash)
         SELECT 'other', 'employee', pin_hash FROM users WHERE username = 'operator';",
    )
    .unwrap();

    let app = crate::web::router(db);
    let owner = session(&app, "operator", "0123").await;
    let staff = session(&app, "staff", "0123").await;
    let other = session(&app, "other", "0123").await;
    assert_eq!(
        send(
            &app,
            &owner,
            "items=1&items=3&location_id=1&line_modifiers=3%3A2"
        )
        .await
        .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let result = send(
        &app, &owner,
        "items=1&items=3&location_id=1&line_modifiers=1%3A2&line_modifiers=3%3A1&custom_text=Mint+tea&save_preset=true&note=Leave+at+reception",
    ).await;
    assert_eq!(result.status(), StatusCode::SEE_OTHER);
    let queue = html(call(&app, Method::GET, "/staff", &staff, "").await).await;
    assert_eq!(queue.matches("data-request-id=").count(), 1);
    for value in [
        "Tea, Coffee, Mint tea",
        "Tea: Milk",
        "Coffee: Sugar",
        "Leave at reception",
    ] {
        assert!(queue.contains(value), "{value}");
    }

    let mine = html(call(&app, Method::GET, MENU, &owner, "").await).await;
    let theirs = html(call(&app, Method::GET, MENU, &other, "").await).await;
    assert!(mine.contains("href=\"/employee/menu?preset_id=1#compose\""));
    assert!(!theirs.contains("Mint tea"));
    assert_eq!(
        send(&app, &other, "presets=1&location_id=1").await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let visibility = "/employee/menu/visibility";
    assert_eq!(
        call(
            &app,
            Method::POST,
            visibility,
            &other,
            "preset_id=1&hidden=true"
        )
        .await
        .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &app,
            Method::POST,
            visibility,
            &owner,
            "preset_id=1&hidden=true"
        )
        .await
        .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        send(&app, &owner, "presets=1&location_id=1").await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &app,
            Method::POST,
            visibility,
            &owner,
            "preset_id=1&hidden=false"
        )
        .await
        .status(),
        StatusCode::NO_CONTENT
    );

    for action in ["action=accept", "action=done"] {
        assert_eq!(
            call(&app, Method::POST, "/staff/requests/1", &staff, action)
                .await
                .status(),
            StatusCode::SEE_OTHER
        );
    }
    let history = html(call(&app, Method::GET, "/admin/history", &owner, "").await).await;
    assert!(history.contains("Tea, Coffee, Mint tea") && history.contains("Leave at reception"));
    assert_eq!(
        send(&app, &owner, "presets=1&location_id=1").await.status(),
        StatusCode::SEE_OTHER
    );
}
