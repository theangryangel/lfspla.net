//! Validated public website URLs for user-edited profiles and teams.

use std::{fmt, str::FromStr};
use url::Url;

/// Maximum accepted length of a user-supplied website URL.
pub const MAX_LEN: usize = 2048;

/// An HTTP or HTTPS website URL with a host and no embedded credentials.
///
/// Bare hosts such as `example.com` default to `https://`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WebsiteUrl(Url);

/// Why a candidate website URL was rejected.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WebsiteUrlError {
    #[error("The website URL is too long")]
    TooLong,
    #[error("Enter an HTTP or HTTPS website without login details")]
    Invalid,
}

impl WebsiteUrl {
    /// Trims, validates, and canonicalizes a user-supplied website URL.
    pub fn parse(value: &str) -> Result<Self, WebsiteUrlError> {
        let trimmed = value.trim();
        if trimmed.len() > MAX_LEN {
            return Err(WebsiteUrlError::TooLong);
        }
        let url = if trimmed.contains("://") {
            Url::parse(trimmed)
        } else {
            Url::parse(&format!("https://{trimmed}"))
        }
        .map_err(|_| WebsiteUrlError::Invalid)?;
        if !matches!(url.scheme(), "http" | "https")
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(WebsiteUrlError::Invalid);
        }
        Ok(Self(url))
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    pub fn url(&self) -> &Url {
        &self.0
    }
}

impl FromStr for WebsiteUrl {
    type Err = WebsiteUrlError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl From<WebsiteUrl> for String {
    fn from(value: WebsiteUrl) -> Self {
        value.0.into()
    }
}

impl fmt::Display for WebsiteUrl {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_bare_hosts_to_https_and_rejects_unsafe_urls() {
        assert_eq!(
            WebsiteUrl::parse("example.com").unwrap().as_str(),
            "https://example.com/"
        );
        assert_eq!(
            WebsiteUrl::parse("  http://example.com/team  ")
                .unwrap()
                .as_str(),
            "http://example.com/team"
        );
        for rejected in [
            "ftp://example.com",
            "https://user:pass@example.com",
            "javascript:alert(1)",
            "https://",
        ] {
            assert_eq!(WebsiteUrl::parse(rejected), Err(WebsiteUrlError::Invalid));
        }
        let too_long = format!("https://example.com/{}", "a".repeat(MAX_LEN));
        assert_eq!(WebsiteUrl::parse(&too_long), Err(WebsiteUrlError::TooLong));
    }
}
