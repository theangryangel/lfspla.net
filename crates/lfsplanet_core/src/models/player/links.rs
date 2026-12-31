//! Optional public links, edited by the account owner.

use std::{fmt, str::FromStr};

use sea_orm::FromJsonQueryResult;
use serde::{Deserialize, Serialize};
use url::Url;
use utoipa::ToSchema;

const MAX_URL_LEN: usize = 2048;

/// Validated, lowercase Twitch channel handle (1 to 25 ASCII letters, digits, or underscores).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(try_from = "String", into = "String")]
#[schema(value_type = String)]
pub struct TwitchChannel(String);

impl TwitchChannel {
    pub fn parse(value: &str) -> Result<Self, &'static str> {
        let channel = value.trim();
        if channel.is_empty()
            || channel.len() > 25
            || !channel
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_')
        {
            return Err("Enter a Twitch channel name using letters, numbers, or underscores");
        }
        Ok(Self(channel.to_ascii_lowercase()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for TwitchChannel {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl FromStr for TwitchChannel {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl From<TwitchChannel> for String {
    fn from(value: TwitchChannel) -> Self {
        value.0
    }
}

impl fmt::Display for TwitchChannel {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Validated canonical HTTPS URL with a host and no embedded login details.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(try_from = "String", into = "String")]
#[schema(value_type = String)]
pub struct HttpsUrl(String);

impl HttpsUrl {
    pub fn parse(value: &str) -> Result<Self, &'static str> {
        let url = parse_https_url(value)?;
        Ok(Self(url.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for HttpsUrl {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl FromStr for HttpsUrl {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl From<HttpsUrl> for String {
    fn from(value: HttpsUrl) -> Self {
        value.0
    }
}

impl fmt::Display for HttpsUrl {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Validated canonical HTTPS URL pointing to a YouTube channel.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(try_from = "String", into = "String")]
#[schema(value_type = String)]
pub struct YouTubeChannel(String);

impl YouTubeChannel {
    pub fn parse(value: &str) -> Result<Self, &'static str> {
        let url = parse_https_url(value)?;
        if !matches!(url.host_str(), Some("youtube.com" | "www.youtube.com"))
            || !(url.path().starts_with("/@")
                || url.path().starts_with("/channel/")
                || url.path().starts_with("/c/")
                || url.path().starts_with("/user/"))
        {
            return Err(
                "Enter a YouTube channel link, such as https://www.youtube.com/@yourchannel",
            );
        }
        Ok(Self(url.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for YouTubeChannel {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl FromStr for YouTubeChannel {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl From<YouTubeChannel> for String {
    fn from(value: YouTubeChannel) -> Self {
        value.0
    }
}

impl fmt::Display for YouTubeChannel {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

fn parse_https_url(value: &str) -> Result<Url, &'static str> {
    let value = value.trim();
    let url = Url::parse(value).map_err(|_| "Enter a valid HTTPS link")?;
    if value.len() > MAX_URL_LEN
        || url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("Enter a valid HTTPS link without login details");
    }
    Ok(url)
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema, FromJsonQueryResult,
)]
#[serde(default)]
pub struct ProfileLinks {
    #[schema(required, value_type = Option<String>)]
    pub twitch_channel: Option<TwitchChannel>,
    #[schema(required, value_type = Option<String>)]
    pub youtube_channel: Option<YouTubeChannel>,
    #[schema(required, value_type = Option<String>)]
    pub website_url: Option<HttpsUrl>,
}

/// Unvalidated public links submitted by an account owner. Blank strings clear fields.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ProfileLinksInput {
    pub twitch_channel: Option<String>,
    pub youtube_channel: Option<String>,
    pub website_url: Option<String>,
}

impl ProfileLinksInput {
    /// Trims, clears blank fields, and parses each remaining link into its domain type.
    pub fn parse(self) -> Result<ProfileLinks, &'static str> {
        Ok(ProfileLinks {
            twitch_channel: non_blank(self.twitch_channel)
                .as_deref()
                .map(TwitchChannel::parse)
                .transpose()?,
            youtube_channel: non_blank(self.youtube_channel)
                .as_deref()
                .map(YouTubeChannel::parse)
                .transpose()?,
            website_url: non_blank(self.website_url)
                .as_deref()
                .map(HttpsUrl::parse)
                .transpose()?,
        })
    }
}

fn non_blank(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_links_and_clears_blank_fields() {
        let links = ProfileLinksInput {
            twitch_channel: Some("  Driver_1 ".into()),
            website_url: Some("  ".into()),
            ..Default::default()
        }
        .parse()
        .unwrap();
        assert_eq!(
            links.twitch_channel.as_ref().map(TwitchChannel::as_str),
            Some("driver_1")
        );
        assert_eq!(links.website_url, None);
    }

    #[test]
    fn rejects_unsafe_urls_and_invalid_platform_identifiers() {
        for website in [
            "javascript:alert(1)",
            "http://example.com",
            "https://user:pass@example.com",
        ] {
            assert!(
                ProfileLinksInput {
                    website_url: Some(website.into()),
                    ..Default::default()
                }
                .parse()
                .is_err()
            );
        }
        for channel in [
            "https://youtube.com.evil.test/@driver",
            "https://www.youtube.com/watch?v=abcdefghijk",
        ] {
            assert!(
                ProfileLinksInput {
                    youtube_channel: Some(channel.into()),
                    ..Default::default()
                }
                .parse()
                .is_err()
            );
        }
        assert!(
            ProfileLinksInput {
                twitch_channel: Some("driver?parent=evil.test".into()),
                ..Default::default()
            }
            .parse()
            .is_err()
        );
    }
}
