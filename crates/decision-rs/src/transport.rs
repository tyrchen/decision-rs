//! The only asynchronous HTTP path: bounded reads, deadlines and explicit retry.

use std::{
    fmt,
    net::IpAddr,
    sync::Arc,
    time::{Duration, SystemTime},
};

use reqwest::{
    Client as ReqwestClient, Request, StatusCode, Url,
    header::{AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue},
};
use secrecy::{ExposeSecret, SecretString};
use tokio::{
    sync::Semaphore,
    time::{Instant, sleep, timeout_at},
};

use crate::{
    Error, QuotaProject, Settings, TokenFetch, TokenSource, backend::Backend, token::fetch_token,
};

/// Shared SDK-controlled connection pool. Redirects and implicit retries are disabled.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct HttpClient(ReqwestClient);
impl HttpClient {
    /// Build the standard pool.
    /// # Errors
    /// Returns Transport if HTTP initialization fails.
    ///
    /// ```no_run
    /// # fn example() -> Result<(), decision_rs::Error> {
    /// let pool = decision_rs::HttpClient::new()?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn new() -> Result<Self, Error> {
        Self::with_pool(Duration::from_secs(90), 8)
    }
    /// Configure pool idle timeout and idle connections per host (1..=128).
    /// # Errors
    /// Returns invalid configuration for out-of-range parameters or Transport on initialization.
    ///
    /// ```no_run
    /// # fn example() -> Result<(), decision_rs::Error> {
    /// let pool = decision_rs::HttpClient::with_pool(std::time::Duration::from_secs(90), 8)?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn with_pool(idle_timeout: Duration, idle_per_host: usize) -> Result<Self, Error> {
        if idle_timeout.is_zero()
            || idle_timeout > Duration::from_secs(600)
            || !(1..=128).contains(&idle_per_host)
        {
            return Err(Error::InvalidConfiguration("connection pool bounds"));
        }
        let inner = ReqwestClient::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .no_gzip()
            .no_brotli()
            .no_zstd()
            .no_deflate()
            .pool_idle_timeout(idle_timeout)
            .pool_max_idle_per_host(idle_per_host)
            .user_agent(concat!("decision-rs/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(Error::Transport)?;
        Ok(Self(inner))
    }
    /// Read-only access for application requests sharing the connection pool.
    ///
    /// ```no_run
    /// # fn example(pool: &decision_rs::HttpClient) -> Result<(), decision_rs::Error> {
    /// let http = pool.as_reqwest();
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub fn as_reqwest(&self) -> &ReqwestClient {
        &self.0
    }
}
const GOOGLE_API_KEY: HeaderName = HeaderName::from_static("x-goog-api-key");
const GOOGLE_USER_PROJECT: HeaderName = HeaderName::from_static("x-goog-user-project");

/// Authentication for an explicitly configured endpoint.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Auth {
    /// API key, redacted in Debug. Sent as `x-goog-api-key` to Gemini endpoints and as
    /// a Bearer credential to every other protocol.
    ApiKey(SecretString),
    /// Short-lived OAuth access token fetched per HTTP attempt and sent as
    /// `Authorization: Bearer` to every protocol, Gemini included. Build with `Auth::token`.
    #[non_exhaustive]
    Token {
        /// Caller-owned token provider; it caches and refreshes.
        source: Arc<dyn TokenSource>,
        /// Gemini only: the project billed for the call, sent as `x-goog-user-project`.
        /// Other protocols reject it when the client is built.
        quota_project: Option<QuotaProject>,
    },
    /// Anonymous authentication, only available with a custom endpoint.
    None,
}
impl Auth {
    /// Authenticate with OAuth access tokens from `source`. A quota project is only
    /// accepted for the Gemini protocol, where Google bills it for the call.
    ///
    /// ```no_run
    /// # fn example(source: std::sync::Arc<dyn decision_rs::TokenSource>) -> Result<(), decision_rs::Error> {
    /// let endpoint = decision_rs::Endpoint::gemini_decisions("https://gateway.example/v1beta/decisions")?;
    /// let auth = decision_rs::Auth::token(source, Some("my-project".parse()?));
    /// let client = decision_rs::Client::for_endpoint(endpoint, auth, "gateway-model".parse()?)?;
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub fn token(source: Arc<dyn TokenSource>, quota_project: Option<QuotaProject>) -> Self {
        Self::Token {
            source,
            quota_project,
        }
    }
    /// Validate the credential independently of the protocol that will carry it.
    pub(crate) fn validate(&self) -> Result<(), Error> {
        self.key().map(drop)
    }
    /// Reject a quota project for any protocol other than Gemini.
    pub(crate) fn check_protocol(&self, backend: Backend) -> Result<(), Error> {
        match (self, backend) {
            (
                Self::Token {
                    quota_project: Some(_),
                    ..
                },
                Backend::OpenAi
                | Backend::Jev
                | Backend::SystemOne
                | Backend::Cloudflare
                | Backend::ClefSystemOne,
            ) => Err(Error::InvalidConfiguration(
                "quota project requires the Gemini protocol",
            )),
            _ => Ok(()),
        }
    }
    fn key(&self) -> Result<Option<&str>, Error> {
        match self {
            Self::None | Self::Token { .. } => Ok(None),
            Self::ApiKey(secret) => {
                let key = secret.expose_secret();
                if key.is_empty() || key.len() > 4096 || !key.bytes().all(|b| b.is_ascii_graphic())
                {
                    return Err(Error::InvalidConfiguration("API key bounds"));
                }
                Ok(Some(key))
            }
        }
    }
    /// Whether an HTTP 401 can be answered by fetching a fresh credential.
    fn refreshes(&self) -> bool {
        matches!(self, Self::Token { .. })
    }
    /// Headers for one HTTP attempt; token sources are consulted here, never cached.
    pub(crate) async fn headers(
        &self,
        backend: Backend,
        fetch: TokenFetch,
    ) -> Result<HeaderMap, Error> {
        let mut headers = HeaderMap::new();
        match self {
            Self::Token {
                source,
                quota_project,
            } => {
                let token = fetch_token(source.as_ref(), fetch).await?;
                headers.insert(AUTHORIZATION, bearer(token.expose_secret())?);
                if let (Backend::Gemini, Some(project)) = (backend, quota_project) {
                    let value = HeaderValue::from_str(project.as_str())
                        .map_err(|_| Error::InvalidConfiguration("quota project"))?;
                    headers.insert(GOOGLE_USER_PROJECT, value);
                }
            }
            Self::ApiKey(_) | Self::None => {
                if let Some((name, value)) = self.header(backend)? {
                    headers.insert(name, value);
                }
            }
        }
        Ok(headers)
    }
    pub(crate) fn header(
        &self,
        backend: Backend,
    ) -> Result<Option<(HeaderName, HeaderValue)>, Error> {
        let Some(key) = self.key()? else {
            return Ok(None);
        };
        let (name, value) = match backend {
            Backend::Gemini => (GOOGLE_API_KEY, HeaderValue::from_str(key)),
            Backend::OpenAi
            | Backend::Jev
            | Backend::SystemOne
            | Backend::Cloudflare
            | Backend::ClefSystemOne => return Ok(Some((AUTHORIZATION, bearer(key)?))),
        };
        let mut value = value.map_err(|_| Error::InvalidConfiguration("API key encoding"))?;
        value.set_sensitive(true);
        Ok(Some((name, value)))
    }
}
/// A sensitive `Bearer` value; inputs are already restricted to visible ASCII.
fn bearer(credential: &str) -> Result<HeaderValue, Error> {
    let mut value = HeaderValue::from_str(&format!("Bearer {credential}"))
        .map_err(|_| Error::InvalidConfiguration("credential encoding"))?;
    value.set_sensitive(true);
    Ok(value)
}
/// Complete custom URL paired with an explicit protocol.
#[derive(Clone)]
#[non_exhaustive]
pub struct Endpoint {
    pub(crate) url: Url,
    pub(crate) backend: Backend,
}
impl fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Endpoint")
            .field("protocol", &self.backend)
            .finish_non_exhaustive()
    }
}
impl Endpoint {
    pub(crate) fn new(url: &str, backend: Backend) -> Result<Self, Error> {
        if url.len() > 2048 {
            return Err(Error::InvalidConfiguration("endpoint length"));
        }
        let parsed = Url::parse(url).map_err(|_| Error::InvalidConfiguration("endpoint URL"))?;
        let local = parsed
            .host_str()
            .and_then(|host| host.trim_matches(['[', ']']).parse::<IpAddr>().ok())
            .is_some_and(|ip| ip.is_loopback());
        if !(parsed.scheme() == "https" || parsed.scheme() == "http" && local)
            || parsed.host().is_none()
            || !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.query().is_some()
            || parsed.fragment().is_some()
        {
            return Err(Error::InvalidConfiguration(
                "endpoint requires HTTPS or literal loopback HTTP, without credentials, query or \
                 fragment",
            ));
        }
        Ok(Self {
            url: parsed,
            backend,
        })
    }
    /// Declare a complete System One endpoint.
    /// # Errors
    /// Rejects invalid or insecure URLs.
    ///
    /// ```no_run
    /// # fn example() -> Result<(), decision_rs::Error> {
    /// let endpoint = decision_rs::Endpoint::system_one("http://127.0.0.1:8080/decisions")?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn system_one(url: &str) -> Result<Self, Error> {
        Self::new(url, Backend::SystemOne)
    }
    /// Declare a self-hosted Clef System One endpoint with bounded rounding tolerance.
    /// # Errors
    /// Rejects invalid or insecure URLs. Use a custom checkpoint model identifier.
    ///
    /// ```no_run
    /// let endpoint = decision_rs::Endpoint::clef_system_one("http://127.0.0.1:30000/v1/systemone")?;
    /// let client = decision_rs::Client::for_endpoint(endpoint, decision_rs::Auth::None, "Cloudflare/clef".parse()?)?;
    /// # Ok::<(), decision_rs::Error>(())
    /// ```
    pub fn clef_system_one(url: &str) -> Result<Self, Error> {
        Self::new(url, Backend::ClefSystemOne)
    }
    /// Declare a complete Jev Decisions endpoint.
    /// # Errors
    /// Rejects invalid or insecure URLs.
    ///
    /// ```no_run
    /// # fn example() -> Result<(), decision_rs::Error> {
    /// let endpoint = decision_rs::Endpoint::jev_decisions("http://127.0.0.1:8080/decisions")?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn jev_decisions(url: &str) -> Result<Self, Error> {
        Self::new(url, Backend::Jev)
    }
    /// Declare a complete `OpenAI` Decisions endpoint.
    /// # Errors
    /// Rejects invalid or insecure URLs.
    ///
    /// ```no_run
    /// # fn example() -> Result<(), decision_rs::Error> {
    /// let endpoint = decision_rs::Endpoint::openai_decisions("http://127.0.0.1:8080/decisions")?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn openai_decisions(url: &str) -> Result<Self, Error> {
        Self::new(url, Backend::OpenAi)
    }
    /// Declare a complete Gemini Decisions endpoint; API keys use `x-goog-api-key`.
    /// # Errors
    /// Rejects invalid or insecure URLs.
    ///
    /// ```no_run
    /// # fn example() -> Result<(), decision_rs::Error> {
    /// let endpoint = decision_rs::Endpoint::gemini_decisions("http://127.0.0.1:8080/v1beta/decisions")?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn gemini_decisions(url: &str) -> Result<Self, Error> {
        Self::new(url, Backend::Gemini)
    }
}
#[derive(Debug)]
pub(crate) struct Transport {
    pub http: HttpClient,
    pub permits: Semaphore,
    pub settings: Settings,
}
struct AttemptError {
    error: Error,
    retry_after: Option<Duration>,
    /// The server answered HTTP 401.
    unauthorized: bool,
}
impl From<Error> for AttemptError {
    fn from(error: Error) -> Self {
        Self {
            error,
            retry_after: None,
            unauthorized: false,
        }
    }
}
fn retry_delay(value: &str) -> Option<Duration> {
    if value.len() > 128 {
        return None;
    }
    value
        .parse::<u64>()
        .ok()
        .map(Duration::from_secs)
        .or_else(|| {
            httpdate::parse_http_date(value)
                .ok()
                .map(|date| date.duration_since(SystemTime::now()).unwrap_or_default())
        })
}
pub(crate) struct Received {
    pub body: Vec<u8>,
    pub request_id: Option<String>,
    pub attempts: u32,
    pub latency: Duration,
}
impl Transport {
    /// The unauthenticated request; `send` adds credentials to every attempt.
    pub fn request(&self, endpoint: &Endpoint, body: Vec<u8>) -> Result<Request, Error> {
        self.http
            .0
            .post(endpoint.url.clone())
            .header(CONTENT_TYPE, "application/json")
            .body(body)
            .build()
            .map_err(Error::Transport)
    }
    /// Send with bounded retries. A token-authenticated attempt rejected with HTTP 401 is
    /// repeated once with a refreshed token, outside the retry budget, at most once per call.
    /// When the next wait (server-requested or computed) cannot fit in the deadline, the
    /// last retryable error is returned without waiting; `Error::Timeout` means the deadline
    /// actually expired while queueing, sending or reading.
    pub async fn send(
        &self,
        request: Request,
        backend: Backend,
        auth: &Auth,
    ) -> Result<Received, Error> {
        // A byte-backed request must be clonable before the first send.
        if request.try_clone().is_none() {
            return Err(Error::InvalidConfiguration("request cannot be cloned"));
        }
        let start = Instant::now();
        let deadline = start + self.settings.timeout();
        let mut attempts = 0_u32;
        let mut fetch = TokenFetch::Cached;
        let mut refreshed = false;
        loop {
            attempts = attempts.saturating_add(1);
            let next = request
                .try_clone()
                .ok_or(Error::InvalidConfiguration("request cannot be cloned"))?;
            let result = timeout_at(deadline, self.authorized(next, backend, auth, fetch))
                .await
                .map_err(|_| Error::Timeout)?;
            fetch = TokenFetch::Cached;
            match result {
                Ok((body, request_id)) => {
                    return Ok(Received {
                        body,
                        request_id,
                        attempts,
                        latency: start.elapsed(),
                    });
                }
                Err(failure) if failure.unauthorized && auth.refreshes() && !refreshed => {
                    refreshed = true;
                    fetch = TokenFetch::Refresh;
                }
                Err(failure) => {
                    let error = failure.error;
                    // The single token refresh does not consume the retry budget.
                    let counted = attempts.saturating_sub(u32::from(refreshed));
                    if !cfg!(feature = "retry")
                        || !error.is_retryable()
                        || counted >= self.settings.retry.max_attempts
                    {
                        return Err(error);
                    }
                    let computed = self
                        .settings
                        .retry
                        .initial_backoff_ms
                        .saturating_mul(2_u64.saturating_pow(counted.saturating_sub(1)))
                        .min(self.settings.retry.max_backoff_ms);
                    let wait = failure
                        .retry_after
                        .unwrap_or_else(|| Duration::from_millis(computed));
                    // A wait that cannot end before the deadline leaves no attempt to make:
                    // report the server's answer (a rate limit keeps its delay) at once
                    // instead of a deadline that has not expired yet.
                    if wait >= deadline.saturating_duration_since(Instant::now()) {
                        return Err(error);
                    }
                    sleep(wait).await;
                }
            }
        }
    }
    async fn authorized(
        &self,
        mut request: Request,
        backend: Backend,
        auth: &Auth,
        fetch: TokenFetch,
    ) -> Result<(Vec<u8>, Option<String>), AttemptError> {
        let headers = auth.headers(backend, fetch).await?;
        request.headers_mut().extend(headers);
        self.attempt(request, backend).await
    }
    async fn attempt(
        &self,
        request: Request,
        backend: Backend,
    ) -> Result<(Vec<u8>, Option<String>), AttemptError> {
        let _permit = self
            .permits
            .acquire()
            .await
            .map_err(|_| Error::InvalidConfiguration("closed concurrency pool"))?;
        let mut response = self
            .http
            .0
            .execute(request)
            .await
            .map_err(|e| Error::Transport(e.without_url()))?;
        let status = response.status();
        let request_id = response
            .headers()
            .get("x-request-id")
            .or_else(|| {
                matches!(backend, Backend::Cloudflare)
                    .then(|| response.headers().get("cf-ray"))
                    .flatten()
            })
            .map(|value| {
                value
                    .to_str()
                    .map_err(|_| Error::protocol("request ID encoding"))
                    .and_then(|value| crate::backend::bounded_identifier(value, 256))
            })
            .transpose()?;
        let retry_after = response
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(retry_delay);
        let mut body = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|e| Error::Transport(e.without_url()))?
        {
            let size = body
                .len()
                .checked_add(chunk.len())
                .ok_or_else(|| Error::protocol("response size"))?;
            if size > self.settings.limits.response_bytes {
                return Err(Error::protocol("response size").into());
            }
            body.extend_from_slice(&chunk);
        }
        if !status.is_success() {
            let error = backend.http_error(
                status.as_u16(),
                &body,
                retry_after.map(|d| d.as_secs().saturating_add(u64::from(d.subsec_nanos() != 0))),
                request_id,
            );
            // Some protocols carry the delay in the error body rather than a header.
            let retry_after = retry_after.or(match error {
                Error::RateLimited {
                    retry_after_secs: Some(secs),
                } => Some(Duration::from_secs(secs)),
                _ => None,
            });
            return Err(AttemptError {
                error,
                retry_after,
                unauthorized: status == StatusCode::UNAUTHORIZED,
            });
        }
        Ok((body, request_id))
    }
}
