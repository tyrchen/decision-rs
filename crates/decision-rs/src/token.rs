//! Caller-supplied short-lived bearer tokens and Google quota projects.
//!
//! `TokenSource` returns a boxed future instead of using `async fn`: clients hold the
//! source as `Arc<dyn TokenSource>`, which requires an object-safe trait. A boxed future is
//! the shape `async-trait` would generate, written out so implementors need no extra
//! dependency or macro. The SDK depends on no identity library; callers adapt theirs
//! (for example a workload identity federation credential that caches and refreshes).

use std::{error::Error as StdError, fmt, future::Future, pin::Pin, str::FromStr};

use secrecy::{ExposeSecret, SecretString};

use crate::Error;

/// Largest accepted access token, in bytes.
const MAX_TOKEN_BYTES: usize = 8192;
/// Largest accepted quota project identifier, in bytes.
const MAX_QUOTA_PROJECT_BYTES: usize = 128;

/// Failure reported by a `TokenSource`; surfaced as `Error::TokenSource`.
pub type TokenError = Box<dyn StdError + Send + Sync + 'static>;

/// Future returned by `TokenSource::token`.
pub type TokenFuture<'a> =
    Pin<Box<dyn Future<Output = Result<SecretString, TokenError>> + Send + 'a>>;

/// Whether the SDK accepts a cached token or needs a newly minted one.
///
/// ```
/// assert_ne!(decision_rs::TokenFetch::Cached, decision_rs::TokenFetch::Refresh);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenFetch {
    /// Any token the source still considers valid, typically from its cache.
    Cached,
    /// The server rejected the previous token with HTTP 401; bypass any cache.
    Refresh,
}

/// Supplies OAuth access tokens sent as `Authorization: Bearer`.
///
/// The SDK calls `token` once per HTTP attempt with `TokenFetch::Cached`, and once more with
/// `TokenFetch::Refresh` after an HTTP 401 before retrying that attempt a single time.
/// Implementations own caching and refresh; the SDK never stores a token beyond one request.
/// Token fetches count against the request deadline.
///
/// ```
/// use std::sync::Arc;
/// use decision_rs::{TokenFetch, TokenFuture, TokenSource};
///
/// #[derive(Debug)]
/// struct Static(decision_rs::SecretString);
/// impl TokenSource for Static {
///     fn token(&self, _fetch: TokenFetch) -> TokenFuture<'_> {
///         let token = self.0.clone();
///         Box::pin(async move { Ok(token) })
///     }
/// }
/// let source: Arc<dyn TokenSource> = Arc::new(Static("ya29.example".into()));
/// ```
pub trait TokenSource: Send + Sync + fmt::Debug {
    /// Return an access token. Errors become `Error::TokenSource` and are not retried.
    fn token(&self, fetch: TokenFetch) -> TokenFuture<'_>;
}

/// Fetch and validate a token: non-empty visible ASCII, at most 8 KiB.
pub(crate) async fn fetch_token(
    source: &dyn TokenSource,
    fetch: TokenFetch,
) -> Result<SecretString, Error> {
    let token = source.token(fetch).await.map_err(Error::TokenSource)?;
    let value = token.expose_secret();
    if value.is_empty()
        || value.len() > MAX_TOKEN_BYTES
        || !value.bytes().all(|b| b.is_ascii_graphic())
    {
        return Err(Error::TokenSource("access token bounds".into()));
    }
    Ok(token)
}

/// A Google Cloud project billed for keyless Gemini calls (`x-goog-user-project`).
///
/// Accepts project IDs, project numbers and legacy domain-scoped IDs: 1..=128 bytes of
/// ASCII letters, digits, `-`, `.` and `:`.
///
/// ```
/// let project: decision_rs::QuotaProject = "my-project".parse()?;
/// assert_eq!(project.as_str(), "my-project");
/// assert!("bad project".parse::<decision_rs::QuotaProject>().is_err());
/// # Ok::<(), decision_rs::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct QuotaProject(String);

impl QuotaProject {
    /// Borrow the validated identifier.
    ///
    /// ```
    /// let project: decision_rs::QuotaProject = "123456789012".parse()?;
    /// assert_eq!(project.as_str(), "123456789012");
    /// # Ok::<(), decision_rs::Error>(())
    /// ```
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl FromStr for QuotaProject {
    type Err = Error;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.is_empty()
            || value.len() > MAX_QUOTA_PROJECT_BYTES
            || !value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b':'))
        {
            return Err(Error::InvalidConfiguration("quota project"));
        }
        Ok(Self(value.to_owned()))
    }
}
impl TryFrom<&str> for QuotaProject {
    type Error = Error;
    fn try_from(value: &str) -> Result<Self, Self::Error> {
        value.parse()
    }
}
impl fmt::Display for QuotaProject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case("cellis-prod", true)]
    #[case("123456789012", true)]
    #[case("example.com:project", true)]
    #[case("", false)]
    #[case("has space", false)]
    #[case("项目", false)]
    #[case("a/b", false)]
    fn test_should_validate_quota_projects(#[case] value: &str, #[case] valid: bool) {
        assert_eq!(value.parse::<QuotaProject>().is_ok(), valid);
        assert_eq!(QuotaProject::try_from(value).is_ok(), valid);
    }
    #[test]
    fn test_should_bound_quota_project_length() {
        assert!("a".repeat(128).parse::<QuotaProject>().is_ok());
        assert!("a".repeat(129).parse::<QuotaProject>().is_err());
    }
    #[derive(Debug)]
    struct Fixed(&'static str);
    impl TokenSource for Fixed {
        fn token(&self, _fetch: TokenFetch) -> TokenFuture<'_> {
            Box::pin(async move { Ok(SecretString::from(self.0)) })
        }
    }
    #[rstest]
    #[case("", false)]
    #[case("tok en", false)]
    #[case("ya29.valid-token_value", true)]
    #[tokio::test]
    async fn test_should_validate_fetched_tokens(#[case] value: &'static str, #[case] valid: bool) {
        let result = fetch_token(&Fixed(value), TokenFetch::Cached).await;
        match (valid, result) {
            (true, Ok(_)) | (false, Err(Error::TokenSource(_))) => {}
            (_, other) => panic!("unexpected {other:?}"),
        }
    }
}
