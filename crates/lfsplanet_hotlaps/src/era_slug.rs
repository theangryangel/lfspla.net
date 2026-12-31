//! Validated public names for ranking eras.

use sea_orm::{
    ColIdx, DbErr, QueryResult, TryGetError, TryGetable,
    sea_query::{ArrayType, ColumnType, Nullable, Value, ValueType, ValueTypeErr},
};
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// A non-empty era name that is safe to use as one path component.
#[derive(Clone, Debug, Eq, PartialEq, Hash, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(try_from = "String", into = "String")]
pub struct EraSlug(String);

/// Why a candidate era slug was rejected.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("era slug must be a non-empty, single safe path component: {0:?}")]
pub struct EraSlugError(String);

impl EraSlug {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for EraSlug {
    type Error = EraSlugError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.is_empty()
            || std::path::Path::new(&value).components().count() != 1
            || matches!(value.as_str(), "." | "..")
            || value.contains(std::path::MAIN_SEPARATOR)
        {
            return Err(EraSlugError(value));
        }
        Ok(Self(value))
    }
}

impl FromStr for EraSlug {
    type Err = EraSlugError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        value.to_owned().try_into()
    }
}

impl From<EraSlug> for String {
    fn from(value: EraSlug) -> Self {
        value.0
    }
}

impl fmt::Display for EraSlug {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl From<EraSlug> for Value {
    fn from(value: EraSlug) -> Self {
        value.0.into()
    }
}

impl TryGetable for EraSlug {
    fn try_get_by<I: ColIdx>(res: &QueryResult, index: I) -> Result<Self, TryGetError> {
        let value = String::try_get_by(res, index)?;
        <Self as TryFrom<String>>::try_from(value).map_err(|error| {
            TryGetError::DbErr(DbErr::Type(format!("invalid era slug stored: {error}")))
        })
    }
}

impl ValueType for EraSlug {
    fn try_from(v: Value) -> Result<Self, ValueTypeErr> {
        let value = <String as ValueType>::try_from(v)?;
        <Self as TryFrom<String>>::try_from(value).map_err(|_| ValueTypeErr)
    }

    fn type_name() -> String {
        stringify!(EraSlug).to_owned()
    }

    fn array_type() -> ArrayType {
        ArrayType::String
    }

    fn column_type() -> ColumnType {
        <String as ValueType>::column_type()
    }
}

impl Nullable for EraSlug {
    fn null() -> Value {
        <String as Nullable>::null()
    }
}
