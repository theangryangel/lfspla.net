use super::*;
use axum::{
    Extension,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use lfsplanet_core::models::player;
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, sea_query::Expr};
use serde_json::{Value, json};
use std::sync::Arc;
use tower::ServiceExt;
use tower_sessions::{MemoryStore, Session};

struct Client {
    state: ApiState,
}

impl Client {
    async fn call_session(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Value,
        session: Session,
        csrf: Option<&str>,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", "application/json");
        if let Some(token) = token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        if let Some(csrf) = csrf {
            request = request.header("X-CSRF-Token", csrf);
        }
        let response = crate::api::router(self.state.hotlaps.max_spr_upload_bytes())
            .with_state(self.state.clone())
            .layer(Extension(session))
            .oneshot(request.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        let value = serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| json!({"text": String::from_utf8_lossy(&bytes)}));
        (status, value)
    }

    async fn call(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Value,
    ) -> (StatusCode, Value) {
        let session = Session::new(None, Arc::new(MemoryStore::default()), None);
        self.call_session(method, path, token, body, session, None)
            .await
    }

    async fn expect(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Value,
        status: StatusCode,
    ) -> Value {
        let (actual, value) = self.call(method, path, token, body).await;
        assert_eq!(actual, status, "{method} {path}: {value}");
        value
    }

    async fn create_invite(&self, team_id: i64, token: &str, body: Value) -> Value {
        self.expect(
            "POST",
            &format!("/api/v1/teams/{team_id}/invites"),
            Some(token),
            body,
            StatusCode::CREATED,
        )
        .await
    }

    async fn owner_count(&self, team_id: i64) -> usize {
        let detail = self
            .expect(
                "GET",
                &format!("/api/v1/teams/{team_id}"),
                None,
                Value::Null,
                StatusCode::OK,
            )
            .await;
        detail["members"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|m| m["role"] == "owner")
            .count()
    }
}

fn details() -> Value {
    json!({"name":"Management test", "tag":"[T]", "description":"About", "website_url":"example.com", "tags":["race","drift"], "accepts_applications":false})
}

async fn fixture(pool: sqlx::PgPool) -> anyhow::Result<(Client, Vec<(i64, String)>)> {
    let state = ApiState::for_tests(sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(
        pool,
    ));
    let mut players = Vec::new();
    for name in ["manage-owner", "manage-member", "manage-other"] {
        let player = player::ActiveModel {
            lfs_username: sea_orm::Set(name.to_owned()),
            display_name: sea_orm::Set(name.to_owned()),
            ..Default::default()
        }
        .insert(&state.database)
        .await?;
        let token = crate::personal_access_token::Model::create(
            &state.database,
            player.id,
            "test",
            time::OffsetDateTime::now_utc() + time::Duration::days(1),
        )
        .await?;
        players.push((player.id, token.token));
    }
    Ok((Client { state }, players))
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn team_management_enforces_roles_and_preserves_ownership(
    pool: sqlx::PgPool,
) -> anyhow::Result<()> {
    let (c, players) = fixture(pool).await?;
    let (owner, token) = &players[0];
    let (member, member_token) = &players[1];

    c.expect(
        "POST",
        "/api/v1/teams",
        None,
        details(),
        StatusCode::UNAUTHORIZED,
    )
    .await;
    let mut invalid = details();
    invalid["name"] = json!(" ");
    c.expect(
        "POST",
        "/api/v1/teams",
        Some(token),
        invalid,
        StatusCode::BAD_REQUEST,
    )
    .await;

    let created = c
        .expect(
            "POST",
            "/api/v1/teams",
            Some(token),
            details(),
            StatusCode::CREATED,
        )
        .await;
    let id = created["id"].as_i64().unwrap();
    let base = format!("/api/v1/teams/{id}");
    assert_eq!(created["website_url"], "https://example.com/");

    // Non-owners cannot edit or create invites; sole owner cannot leave.
    c.expect(
        "PUT",
        &base,
        Some(member_token),
        details(),
        StatusCode::FORBIDDEN,
    )
    .await;
    c.expect(
        "DELETE",
        &format!("{base}/members/{owner}"),
        Some(token),
        Value::Null,
        StatusCode::CONFLICT,
    )
    .await;
    c.expect(
        "POST",
        &format!("{base}/invites"),
        Some(member_token),
        json!({}),
        StatusCode::FORBIDDEN,
    )
    .await;
    c.expect(
        "POST",
        &format!("{base}/invites"),
        Some(token),
        json!({"max_uses":0}),
        StatusCode::BAD_REQUEST,
    )
    .await;

    // Invite preview, idempotent acceptance, and cross-team revoke isolation.
    let invite = c
        .create_invite(id, token, json!({"expires_in_days":7}))
        .await;
    let invite_path = format!("/api/v1/team-invites/{}", invite["token"].as_str().unwrap());
    c.expect("GET", &invite_path, None, Value::Null, StatusCode::OK)
        .await;
    c.expect(
        "POST",
        &format!("{invite_path}/accept"),
        Some(member_token),
        Value::Null,
        StatusCode::OK,
    )
    .await;
    c.expect(
        "POST",
        &format!("{invite_path}/accept"),
        Some(member_token),
        Value::Null,
        StatusCode::OK,
    )
    .await;

    let invites = c
        .expect(
            "GET",
            &format!("{base}/invites"),
            Some(token),
            Value::Null,
            StatusCode::OK,
        )
        .await;
    assert_eq!(invites["items"][0]["uses"], 1);
    assert!(invites["items"][0].get("token").is_none());

    let other_team = c
        .expect(
            "POST",
            "/api/v1/teams",
            Some(token),
            details(),
            StatusCode::CREATED,
        )
        .await;
    c.expect(
        "DELETE",
        &format!(
            "/api/v1/teams/{}/invites/{}",
            other_team["id"], invite["invite"]["id"]
        ),
        Some(token),
        Value::Null,
        StatusCode::NOT_FOUND,
    )
    .await;

    // Revoking an invite is idempotent and preserves `revoked_at`.
    let spare = c.create_invite(id, token, json!({})).await;
    let spare_id = spare["invite"]["id"].clone();
    let spare_path = format!("{base}/invites/{spare_id}");
    c.expect(
        "DELETE",
        &spare_path,
        Some(token),
        Value::Null,
        StatusCode::NO_CONTENT,
    )
    .await;
    let first_revoked = c
        .expect(
            "GET",
            &format!("{base}/invites"),
            Some(token),
            Value::Null,
            StatusCode::OK,
        )
        .await["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == spare_id)
        .unwrap()["revoked_at"]
        .clone();
    assert!(!first_revoked.is_null());
    c.expect(
        "DELETE",
        &spare_path,
        Some(token),
        Value::Null,
        StatusCode::NO_CONTENT,
    )
    .await;
    let second_revoked = c
        .expect(
            "GET",
            &format!("{base}/invites"),
            Some(token),
            Value::Null,
            StatusCode::OK,
        )
        .await["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == spare_id)
        .unwrap()["revoked_at"]
        .clone();
    assert_eq!(second_revoked, first_revoked);

    // Transferring ownership revokes existing invites and shifts permissions.
    c.expect(
        "POST",
        &format!("{base}/transfer-ownership"),
        Some(token),
        json!({"player_id":member}),
        StatusCode::NO_CONTENT,
    )
    .await;
    c.expect(
        "GET",
        &invite_path,
        None,
        Value::Null,
        StatusCode::NOT_FOUND,
    )
    .await;
    c.expect("PUT", &base, Some(token), details(), StatusCode::FORBIDDEN)
        .await;
    c.expect(
        "PUT",
        &base,
        Some(member_token),
        details(),
        StatusCode::NO_CONTENT,
    )
    .await;
    c.expect(
        "DELETE",
        &format!("{base}/members/{owner}"),
        Some(token),
        Value::Null,
        StatusCode::NO_CONTENT,
    )
    .await;
    c.expect(
        "DELETE",
        &format!("{base}/members/{member}"),
        Some(member_token),
        Value::Null,
        StatusCode::CONFLICT,
    )
    .await;

    // Disbanding revokes invites, blocks new invites and applications, and reactivation does not restore revoked invites.
    let invite = c.create_invite(id, member_token, json!({})).await;
    c.expect(
        "PUT",
        &format!("{base}/status"),
        Some(member_token),
        json!({"status":"disbanded"}),
        StatusCode::NO_CONTENT,
    )
    .await;
    c.expect(
        "POST",
        &format!("{base}/invites"),
        Some(member_token),
        json!({}),
        StatusCode::CONFLICT,
    )
    .await;
    let mut open = details();
    open["accepts_applications"] = json!(true);
    c.expect("PUT", &base, Some(member_token), open, StatusCode::CONFLICT)
        .await;
    c.expect(
        "PUT",
        &format!("{base}/status"),
        Some(member_token),
        json!({"status":"active"}),
        StatusCode::NO_CONTENT,
    )
    .await;
    c.expect(
        "GET",
        &format!("/api/v1/team-invites/{}", invite["token"].as_str().unwrap()),
        None,
        Value::Null,
        StatusCode::NOT_FOUND,
    )
    .await;
    Ok(())
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn limited_invites_are_atomic_and_browser_writes_require_csrf(
    pool: sqlx::PgPool,
) -> anyhow::Result<()> {
    let (c, players) = fixture(pool).await?;
    let (owner, token) = &players[0];
    let session = Session::new(None, Arc::new(MemoryStore::default()), None);
    crate::api::extractors::login(&session, *owner).await?;
    let csrf = crate::api::extractors::csrf_token(&session).await?;

    assert_eq!(
        c.call_session(
            "POST",
            "/api/v1/teams",
            None,
            details(),
            session.clone(),
            None
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    let (status, created) = c
        .call_session(
            "POST",
            "/api/v1/teams",
            None,
            details(),
            session,
            Some(&csrf),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);

    let id = created["id"].as_i64().unwrap();
    let invite = c.create_invite(id, token, json!({"max_uses":1})).await;
    let accept = format!(
        "/api/v1/team-invites/{}/accept",
        invite["token"].as_str().unwrap()
    );
    let (first, second) = tokio::join!(
        c.call("POST", &accept, Some(&players[1].1), Value::Null),
        c.call("POST", &accept, Some(&players[2].1), Value::Null)
    );
    let mut statuses = [first.0.as_u16(), second.0.as_u16()];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 404]);

    let expiring = c
        .create_invite(id, token, json!({"expires_in_days":1}))
        .await;
    let invite_id = expiring["invite"]["id"].as_i64().unwrap();
    lfsplanet_core::models::team::invite::Entity::update_many()
        .col_expr(
            lfsplanet_core::models::team::invite::Column::ExpiresAt,
            Expr::value(time::OffsetDateTime::UNIX_EPOCH),
        )
        .filter(lfsplanet_core::models::team::invite::Column::Id.eq(invite_id))
        .exec(&c.state.database)
        .await?;
    c.expect(
        "GET",
        &format!(
            "/api/v1/team-invites/{}",
            expiring["token"].as_str().unwrap()
        ),
        None,
        Value::Null,
        StatusCode::NOT_FOUND,
    )
    .await;
    Ok(())
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn mine_filters_owner_and_member_teams_before_pagination(
    pool: sqlx::PgPool,
) -> anyhow::Result<()> {
    let (c, players) = fixture(pool).await?;
    let (_, owner_token) = &players[0];
    let (_, member_token) = &players[1];
    let (_, other_token) = &players[2];

    c.expect(
        "GET",
        "/api/v1/teams?mine=true",
        None,
        Value::Null,
        StatusCode::UNAUTHORIZED,
    )
    .await;

    let mut owned_body = details();
    owned_body["name"] = json!("mine-test A");
    owned_body["tags"] = json!(["race"]);
    let owned = c
        .expect(
            "POST",
            "/api/v1/teams",
            Some(owner_token),
            owned_body,
            StatusCode::CREATED,
        )
        .await;

    let mut joined_body = details();
    joined_body["name"] = json!("mine-test B");
    joined_body["tags"] = json!(["drift"]);
    joined_body["accepts_applications"] = json!(true);
    let joined = c
        .expect(
            "POST",
            "/api/v1/teams",
            Some(member_token),
            joined_body,
            StatusCode::CREATED,
        )
        .await;

    let mut other_body = details();
    other_body["name"] = json!("mine-test C");
    c.expect(
        "POST",
        "/api/v1/teams",
        Some(other_token),
        other_body,
        StatusCode::CREATED,
    )
    .await;

    let invite = c
        .create_invite(joined["id"].as_i64().unwrap(), member_token, json!({}))
        .await;
    c.expect(
        "POST",
        &format!(
            "/api/v1/team-invites/{}/accept",
            invite["token"].as_str().unwrap()
        ),
        Some(owner_token),
        Value::Null,
        StatusCode::OK,
    )
    .await;

    let p1 = c
        .expect(
            "GET",
            "/api/v1/teams?mine=true&q=mine-test&per_page=1",
            Some(owner_token),
            Value::Null,
            StatusCode::OK,
        )
        .await;
    assert_eq!(
        (&p1["pagination"]["total_items"], &p1["items"][0]["id"]),
        (&json!(2), &owned["id"])
    );
    let p2 = c
        .expect(
            "GET",
            "/api/v1/teams?mine=true&q=mine-test&per_page=1&page=2",
            Some(owner_token),
            Value::Null,
            StatusCode::OK,
        )
        .await;
    assert_eq!(
        (&p2["items"][0]["id"], &p2["items"][0]["member_count"]),
        (&joined["id"], &json!(2))
    );

    let filtered = c
        .expect(
            "GET",
            "/api/v1/teams?mine=true&discipline=drift&accepts_applications=true",
            Some(owner_token),
            Value::Null,
            StatusCode::OK,
        )
        .await;
    assert_eq!(
        (
            &filtered["pagination"]["total_items"],
            &filtered["items"][0]["id"]
        ),
        (&json!(1), &joined["id"])
    );

    let session = Session::new(None, Arc::new(MemoryStore::default()), None);
    crate::api::extractors::login(&session, players[0].0).await?;
    let (_, cookie) = c
        .call_session(
            "GET",
            "/api/v1/teams?mine=true",
            None,
            Value::Null,
            session,
            None,
        )
        .await;
    assert_eq!(cookie["pagination"]["total_items"], 2);

    let all = c
        .expect(
            "GET",
            "/api/v1/teams?q=mine-test&mine=false",
            None,
            Value::Null,
            StatusCode::OK,
        )
        .await;
    assert_eq!(all["pagination"]["total_items"], 3);
    Ok(())
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn multiple_owners_can_manage_roles_without_losing_the_last_owner(
    pool: sqlx::PgPool,
) -> anyhow::Result<()> {
    let (c, players) = fixture(pool).await?;
    let (first, first_token) = &players[0];
    let (second, second_token) = &players[1];

    let created = c
        .expect(
            "POST",
            "/api/v1/teams",
            Some(first_token),
            details(),
            StatusCode::CREATED,
        )
        .await;
    let id = created["id"].as_i64().unwrap();
    let base = format!("/api/v1/teams/{id}");
    let first_role = format!("{base}/members/{first}/role");
    let second_role = format!("{base}/members/{second}/role");

    c.expect(
        "PUT",
        &first_role,
        Some(first_token),
        json!({"role":"member"}),
        StatusCode::CONFLICT,
    )
    .await;
    let invite = c.create_invite(id, first_token, json!({})).await;
    c.expect(
        "POST",
        &format!(
            "/api/v1/team-invites/{}/accept",
            invite["token"].as_str().unwrap()
        ),
        Some(second_token),
        Value::Null,
        StatusCode::OK,
    )
    .await;

    // Non-owner cannot promote; owner can promote, then both can edit.
    c.expect(
        "PUT",
        &second_role,
        Some(second_token),
        json!({"role":"owner"}),
        StatusCode::FORBIDDEN,
    )
    .await;
    c.expect(
        "PUT",
        &second_role,
        Some(first_token),
        json!({"role":"owner"}),
        StatusCode::NO_CONTENT,
    )
    .await;
    assert_eq!(c.owner_count(id).await, 2);

    c.expect(
        "PUT",
        &first_role,
        Some(second_token),
        json!({"role":"member"}),
        StatusCode::NO_CONTENT,
    )
    .await;
    c.expect(
        "PUT",
        &base,
        Some(first_token),
        details(),
        StatusCode::FORBIDDEN,
    )
    .await;
    c.expect(
        "PUT",
        &second_role,
        Some(second_token),
        json!({"role":"member"}),
        StatusCode::CONFLICT,
    )
    .await;
    c.expect(
        "PUT",
        &first_role,
        Some(second_token),
        json!({"role":"owner"}),
        StatusCode::NO_CONTENT,
    )
    .await;

    // Concurrent self-demotions cannot leave zero owners.
    let (a, b) = tokio::join!(
        c.call(
            "PUT",
            &first_role,
            Some(first_token),
            json!({"role":"member"})
        ),
        c.call(
            "PUT",
            &second_role,
            Some(second_token),
            json!({"role":"member"})
        )
    );
    let mut statuses = [a.0.as_u16(), b.0.as_u16()];
    statuses.sort_unstable();
    assert_eq!(statuses, [204, 409]);
    assert_eq!(c.owner_count(id).await, 1);
    Ok(())
}
