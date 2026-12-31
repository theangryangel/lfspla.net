//! Public vehicle catalogue, independent of era chart selections.

use crate::web::{
    Db, ErrorResponse, JsonResult, PaginatedResponse, PaginationQuery, WebState,
    attachments as attachment_summary,
};
use axum::{Json, extract::Query};
use lfsplanet_core::models::vehicle::{Column, Entity, VehicleFilter};
use sea_orm::{ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, QuerySelect};
use utoipa_axum::{router::OpenApiRouter, routes};

mod query;
mod response;
use query::VehicleQuery;
use response::ExplorerVehicle;

pub(crate) fn router() -> OpenApiRouter<WebState> {
    OpenApiRouter::new().routes(routes!(list_vehicles))
}

#[utoipa::path(
    get,
    path = "/api/v1/vehicles",
    operation_id = "list_vehicles",
    tag = "vehicles",
    params(VehicleQuery, PaginationQuery),
    responses(
        (status = 200, description = "Available standard vehicles and mods with cached specifications", body = PaginatedResponse<ExplorerVehicle>),
        (status = 400, description = "Invalid filters or pagination", body = ErrorResponse)
    )
)]
pub(crate) async fn list_vehicles(
    Query(query): Query<VehicleQuery>,
    Query(pagination): Query<PaginationQuery>,
    Db(database): Db,
) -> JsonResult<PaginatedResponse<ExplorerVehicle>> {
    query.validate()?;
    let offset = pagination.offset()?;
    let search = query.q.as_deref().unwrap_or("");
    let vehicles = query.filter(
        Entity::find()
            .filter(Column::Available.eq(true))
            .name_or_id_contains(search),
    );
    let total_items = vehicles.clone().count(&database).await?;
    if pagination.per_page == 0 {
        return Ok(Json(pagination.response(Vec::new(), total_items)));
    }
    let vehicles = query
        .order(vehicles)
        .offset(offset)
        .limit(pagination.per_page)
        .all(&database)
        .await?;
    let attachments = attachment_summary::load(
        &database,
        vehicles.iter().filter_map(|v| v.image_attachment_id),
    )
    .await?;
    Ok(Json(PaginatedResponse {
        items: vehicles
            .into_iter()
            .map(|v| ExplorerVehicle::from_record(v, &attachments))
            .collect(),
        pagination: pagination.metadata(total_items),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::test_util::{TestApp, TestResponse};
    use sea_orm::{ActiveModelTrait, ActiveValue::Set};

    async fn request(app: &TestApp, query: &str) -> TestResponse {
        app.get(format!("/api/v1/vehicles{query}")).send().await
    }

    #[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
    #[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
    async fn top_rated_weights_votes_before_filtering_and_pagination(
        pool: sqlx::PgPool,
    ) -> anyhow::Result<()> {
        use serde_json::{Value, json};
        let database = sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(pool);
        lfsplanet_core::catalogue::fixtures::vehicles(&database).await?;
        let template = Entity::find_by_id("XFG".parse::<lfsplanet_core::vehicle_id::VehicleId>()?)
            .one(&database)
            .await?
            .unwrap();
        let available_mod =
            |id, name, rating: Value, votes: Value| (id, name, rating, votes, true, "mod");
        for (id, name, rating, votes, available, kind) in [
            available_mod("AAAA01", "Candidate proven", json!(4.8), json!(200)),
            available_mod("AAAA02", "Candidate new", json!(5), json!(1)),
            available_mod("AAAA03", "Baseline", json!(3), json!(1000)),
            available_mod("AAAA04", "Unrated", json!(5), json!(0)),
            available_mod("AAAA05", "Malformed votes", json!(5), json!("many")),
            available_mod("AAAA06", "Malformed rating", json!("unknown"), json!(10)),
            ("AAAA07", "Hidden", json!(5), json!(1_000_000), false, "mod"),
            (
                "XFG",
                "Standard",
                json!(5),
                json!(1_000_000),
                true,
                "standard",
            ),
        ] {
            let mut vehicle: lfsplanet_core::models::vehicle::ActiveModel = template.clone().into();
            vehicle.id = Set(id.parse()?);
            vehicle.name = Set(name.to_owned());
            vehicle.normalized_name = Set(name.to_lowercase());
            vehicle.kind = Set(kind.to_owned());
            vehicle.available = Set(available);
            vehicle.metadata = Set(Some(serde_json::json!({
                "id": id, "name": name, "version": 1, "wip": false,
                "private": false, "tweakMod": false, "approved": true, "ev": false,
                "rating": rating, "numRatings": votes, "numDownloads": 0,
            })));
            if kind == "standard" {
                vehicle.update(&database).await?;
            } else {
                vehicle.insert(&database).await?;
            }
        }
        let app = TestApp::for_database(database);
        let ranked = request(&app, "?kind=mod&sort=rating").await.json();
        let codes: Vec<_> = ranked["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["code"].as_str().unwrap())
            .collect();
        assert_eq!(
            codes,
            ["AAAA01", "AAAA02", "AAAA03", "AAAA04", "AAAA05", "AAAA06"]
        );
        // The response still exposes the actual average and count, not the score.
        assert_eq!(ranked["items"][0]["rating"], 4.8);
        assert_eq!(ranked["items"][0]["num_ratings"], 200);
        // Searching must not recalculate the prior from just these two results.
        let filtered = request(&app, "?q=Candidate&sort=rating").await.json();
        assert_eq!(filtered["items"][0]["code"], "AAAA01");
        assert_eq!(filtered["pagination"]["total_items"], 2);
        let second = request(&app, "?kind=mod&sort=rating&per_page=1&page=2")
            .await
            .json();
        assert_eq!(second["items"][0]["code"], "AAAA02");
        assert_eq!(second["pagination"]["total_items"], 6);
        Ok(())
    }

    #[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
    #[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
    async fn catalogue_search_and_pagination_without_eras(
        pool: sqlx::PgPool,
    ) -> anyhow::Result<()> {
        let database = sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(pool);
        lfsplanet_core::catalogue::fixtures::vehicles(&database).await?;
        lfsplanet_core::models::Vehicle::refresh(
            &database,
            &[lfsplanet_lfs_net_api::RemoteVehicleMod {
                id: "ABCDEF".to_owned(),
                name: "Test vehicle".to_owned(),
                version: 1,
                class: Some(lfsplanet_lfs_net_api::VehicleClass::SaloonCar),
                author_username: Some("Rubie".to_owned()),
                work_in_progress: false,
                is_private: false,
                is_tweak_mod: false,
                published_at: None,
                cover_thumb_url: None,
                metadata: serde_json::json!({
                    "id": "ABCDEF", "name": "Test vehicle", "wip": false,
                    "private": false, "tweakMod": false,
                    "version": 1, "approved": true, "ev": false,
                    "rating": 4.8, "numRatings": 20, "numDownloads": 100,
                    "vehicle": {"drive": 1, "shiftType": 1, "power": 160,
                        "mass": 1425, "torque": 275, "iceCc": 1998, "powerWeightRatio": 112,
                        "iceNumCylinders": 6, "iceLayout": 0, "maxPowerRpm": 6416,
                        "maxTorqueRpm": 4512, "fuelTankSize": 65}
                }),
            }],
        )
        .await?;
        let mut unavailable: lfsplanet_core::models::vehicle::ActiveModel =
            Entity::find_by_id("XFG".parse::<lfsplanet_core::vehicle_id::VehicleId>()?)
                .one(&database)
                .await?
                .unwrap()
                .into();
        unavailable.available = Set(false);
        unavailable.update(&database).await?;
        let app = TestApp::for_database(database.clone());

        let response = request(&app, "?per_page=3&page=2").await;
        response.assert_status(axum::http::StatusCode::OK);
        let page = response.json();
        assert_eq!(page["items"].as_array().unwrap().len(), 3);
        assert_eq!(page["items"][0]["code"], "RB4");
        assert_eq!(
            page["pagination"],
            serde_json::json!({
                "page": 2, "per_page": 3, "total_items": 20, "total_pages": 7
            })
        );

        let found = request(&app, "?q=%20abcdef%20").await.json();
        assert_eq!(found["items"][0]["code"], "ABCDEF");
        assert_eq!(found["pagination"]["total_items"], 1);
        assert_eq!(found["items"][0]["specifications"]["power_kw"], 160.0);
        assert_eq!(found["items"][0]["author"], "Rubie");
        assert!(found["items"][0]["author_player_id"].as_i64().is_some());
        assert_eq!(found["items"][0]["class"], "saloon_car");
        assert_eq!(
            found["items"][0]["specifications"]["drive"],
            "rear_wheel_drive"
        );
        assert_eq!(
            found["items"][0]["specifications"]["transmission"],
            "h_pattern"
        );
        assert!(found["items"][0].get("metadata").is_none());
        let found = request(&app, "?q=TEST").await.json();
        assert_eq!(found["pagination"]["total_items"], 1);
        for query in ["?q=XFG", "?q=%25", "?page=100"] {
            let found = request(&app, query).await.json();
            assert_eq!(
                found["items"].as_array().unwrap().as_slice(),
                &[] as &[serde_json::Value]
            );
        }

        let filtered = request(&app,
            "?class=saloon_car&author=rubie&approved=true&electric=false&drive=rear_wheel_drive&transmission=h_pattern&min_power_kw=150&max_mass_kg=1500&sort=power"
        ).await.json();
        assert_eq!(filtered["pagination"]["total_items"], 1);
        for query in [
            "?kind=mod&drive=front_wheel_drive",
            "?max_power_kw=100",
            "?min_mass_kg=1500",
            "?electric=true",
            "?approved=false",
        ] {
            assert_eq!(
                request(&app, query).await.json()["pagination"]["total_items"],
                0
            );
        }
        // Author filtering follows the indexed player identity, not a cached name.
        Entity::update_many()
            .filter(Column::Id.eq("ABCDEF"))
            .col_expr(
                Column::AuthorUsername,
                sea_orm::sea_query::Expr::value("outdated-name"),
            )
            .exec(&database)
            .await?;
        assert_eq!(
            request(&app, "?author=%20RUBIE%20").await.json()["pagination"]["total_items"],
            1
        );
        assert_eq!(
            request(&app, "?author=outdated-name").await.json()["pagination"]["total_items"],
            0
        );
        assert_eq!(
            request(&app, "?author=missing").await.json()["pagination"]["total_items"],
            0
        );
        // Unknown specs do not match ranges; malformed JSON numbers also stay unknown.
        Entity::update_many()
            .filter(Column::Id.eq("ABCDEF"))
            .col_expr(
                Column::Metadata,
                sea_orm::sea_query::Expr::value(
                    serde_json::json!({"vehicle": {"power": "unknown"}}),
                ),
            )
            .exec(&database)
            .await?;
        assert_eq!(
            request(&app, "?min_power_kw=0").await.json()["pagination"]["total_items"],
            0
        );
        assert_eq!(
            request(&app, "?sort=power&per_page=100").await.json()["items"]
                .as_array()
                .unwrap()
                .len(),
            20
        );
        for query in [
            "?drive=4",
            "?class=15",
            "?min_power_kw=NaN",
            "?min_mass_kg=2&max_mass_kg=1",
            "?sort=bogus",
        ] {
            request(&app, query)
                .await
                .assert_status(axum::http::StatusCode::BAD_REQUEST);
        }
        Ok(())
    }
}
