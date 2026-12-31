//! A validated name for an LFS installation beneath its configured root.

use sea_orm::{
    ColIdx, DbErr, QueryResult, TryGetError, TryGetable,
    sea_query::{ArrayType, ColumnType, Nullable, Value, ValueType, ValueTypeErr},
};
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// A non-empty, single path component containing lowercase ASCII letters,
/// digits, '.', '_' or '-', excluding '.' and '..'.
#[derive(Clone, Debug, Eq, PartialEq, Hash, Deserialize, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct InstallationId(String);

/// Why a candidate installation identifier was rejected.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "installation must be a path-safe identifier containing lowercase ASCII letters, digits, '.', '_' or '-': {0:?}"
)]
pub struct InstallationIdError(String);

impl InstallationId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for InstallationId {
    type Error = InstallationIdError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.is_empty()
            || matches!(value.as_str(), "." | "..")
            || !value.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"._-".contains(&byte)
            })
        {
            return Err(InstallationIdError(value));
        }
        Ok(Self(value))
    }
}

impl FromStr for InstallationId {
    type Err = InstallationIdError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        value.to_owned().try_into()
    }
}

impl From<InstallationId> for String {
    fn from(value: InstallationId) -> Self {
        value.0
    }
}

impl fmt::Display for InstallationId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl From<InstallationId> for Value {
    fn from(value: InstallationId) -> Self {
        value.0.into()
    }
}

impl TryGetable for InstallationId {
    fn try_get_by<I: ColIdx>(res: &QueryResult, index: I) -> Result<Self, TryGetError> {
        let value = String::try_get_by(res, index)?;
        <Self as TryFrom<String>>::try_from(value).map_err(|error| {
            TryGetError::DbErr(DbErr::Type(format!(
                "invalid installation identifier stored: {error}"
            )))
        })
    }
}

impl ValueType for InstallationId {
    fn try_from(v: Value) -> Result<Self, ValueTypeErr> {
        let value = <String as ValueType>::try_from(v)?;
        <Self as TryFrom<String>>::try_from(value).map_err(|_| ValueTypeErr)
    }

    fn type_name() -> String {
        stringify!(InstallationId).to_owned()
    }

    fn array_type() -> ArrayType {
        ArrayType::String
    }

    fn column_type() -> ColumnType {
        <String as ValueType>::column_type()
    }
}

impl Nullable for InstallationId {
    fn null() -> Value {
        <String as Nullable>::null()
    }
}
