//! ISO country catalogue endpoint.

use crate::{ApiError, CodeNameSummary, CoreApiState, ErrorResponse, ListResponse};
use axum::{Json, extract::Query};
use celes::Country;
use lfsplanet_core::country::CountryFlagsExt;
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::{router::OpenApiRouter, routes};

/// Search for the country catalogue.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct CountrySearchQuery {
    /// Country code or name search text.
    q: Option<String>,
}

/// Builds country catalogue routes.
pub(super) fn router() -> OpenApiRouter<CoreApiState> {
    OpenApiRouter::new()
        .routes(routes!(list))
        .routes(routes!(flags))
}

#[utoipa::path(
    get,
    path = "/api/v1/countries",
    operation_id = "list_countries",
    tag = "countries",
    params(CountrySearchQuery),
    responses(
        (status = 200, description = "Available countries", body = ListResponse<CodeNameSummary>)
    )
)]
pub(crate) async fn list(
    Query(query): Query<CountrySearchQuery>,
) -> Result<Json<ListResponse<CodeNameSummary>>, ApiError> {
    let search = query.q.as_deref().unwrap_or_default().trim().to_lowercase();
    let mut countries: Vec<CodeNameSummary> = Country::get_countries()
        .into_iter()
        .map(|country| CodeNameSummary::new(country.alpha2, country.long_name))
        .filter(|country| country.matches(&search))
        .collect();
    // Put exact code matches first; keep catalogue order for other matches.
    countries.sort_by_key(|country| !country.code.eq_ignore_ascii_case(&search));
    Ok(Json(ListResponse::from(countries)))
}

#[utoipa::path(
    get,
    path = "/api/v1/countries/{code}/flags",
    operation_id = "list_country_flags",
    tag = "countries",
    params(("code" = String, Path, description = "ISO alpha-2 country code")),
    responses(
        (status = 200, description = "Available display flags, national flag first", body = ListResponse<CodeNameSummary>),
        (status = 400, description = "Invalid country code", body = ErrorResponse)
    )
)]
pub(crate) async fn flags(
    axum::extract::Path(code): axum::extract::Path<String>,
) -> Result<Json<ListResponse<CodeNameSummary>>, ApiError> {
    let country = Country::from_alpha2(code.to_ascii_uppercase()).map_err(|_| {
        ApiError::new(
            axum::http::StatusCode::BAD_REQUEST,
            "invalid_country_code",
            "Choose a valid country code",
        )
    })?;
    Ok(Json(ListResponse::from(
        country
            .flags()
            .into_iter()
            .map(|flag| CodeNameSummary::new(flag.code.as_str(), flag.name))
            .collect::<Vec<_>>(),
    )))
}
