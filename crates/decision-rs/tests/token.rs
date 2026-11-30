//! OAuth bearer-token authentication against local endpoints; no external requests.

use std::{
    io,
    sync::{Arc, Mutex},
};

use decision_rs::{
    Auth, Client, Endpoint, Error, HttpClient, Model, Provider, Questions, QuotaProject,
    RetryConfig, Settings, TokenFetch, TokenFuture, TokenSource,
};
use rstest::rstest;
use secrecy::SecretString;
use serde_json::{Value, json};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{header, method, path},
};

const CACHED: &str = "cached-token-value";
const FRESH: &str = "fresh-token-value";

/// Records every fetch; returns a distinct token for cached and refreshed requests.
#[derive(Debug, Default)]
struct Recording {
    fetches: Mutex<Vec<TokenFetch>>,
    failing: bool,
}
impl Recording {
    fn failing() -> Self {
        Self {
            failing: true,
            ..Self::default()
        }
    }
    fn fetches(&self) -> Vec<TokenFetch> {
        self.fetches.lock().unwrap().clone()
    }
}
impl TokenSource for Recording {
    fn token(&self, fetch: TokenFetch) -> TokenFuture<'_> {
        self.fetches.lock().unwrap().push(fetch);
        let failing = self.failing;
        Box::pin(async move {
            if failing {
                return Err(io::Error::other("identity provider unavailable").into());
            }
            Ok(SecretString::from(match fetch {
                TokenFetch::Cached => CACHED,
                TokenFetch::Refresh => FRESH,
            }))
        })
    }
}
/// Returns a fixed, possibly malformed token.
#[derive(Debug)]
struct Fixed(&'static str);
impl TokenSource for Fixed {
    fn token(&self, _fetch: TokenFetch) -> TokenFuture<'_> {
        Box::pin(async move { Ok(SecretString::from(self.0)) })
    }
}

fn schema() -> Questions {
    Questions::builder()
        .predicate("p", "Condition?")
        .build()
        .unwrap()
}
fn gemini_body() -> Value {
    json!({"answers":{"p":{"type":"noul","noul":0.9,"confidence":0.9}},
        "usage":{"total_input_tokens":5,"total_output_tokens":0,"total_tokens":5}})
}
fn openai_body() -> Value {
    json!({"model":"returned-model","id":"response-1",
        "answers":[{"name":"p","type":"predicate","probability":0.9}],
        "usage":{"input_tokens":5,"output_tokens":0,"total_tokens":5}})
}
fn project() -> QuotaProject {
    "billing-project".parse().unwrap()
}
fn gemini(server: &MockServer, auth: Auth, retry: RetryConfig) -> Client {
    let endpoint =
        Endpoint::gemini_decisions(&format!("{}/v1beta/decisions", server.uri())).unwrap();
    let mut settings = Settings::default();
    settings.retry = retry;
    Client::for_endpoint_with(
        endpoint,
        auth,
        "fixture-model".parse().unwrap(),
        HttpClient::new().unwrap(),
        settings,
    )
    .unwrap()
}
fn bearer(token: &str) -> String {
    format!("Bearer {token}")
}

#[rstest]
#[case(Some("billing-project"))]
#[case(None)]
#[tokio::test]
async fn test_should_send_gemini_bearer_and_user_project(#[case] quota: Option<&str>) {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1beta/decisions"))
        .and(header("authorization", bearer(CACHED).as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_json(gemini_body()))
        .expect(1)
        .mount(&server)
        .await;
    let source = Arc::new(Recording::default());
    let quota_project = quota.map(|value| value.parse().unwrap());
    let client = gemini(
        &server,
        Auth::token(source.clone(), quota_project),
        RetryConfig::disabled(),
    );
    let response = client.ask("ticket", &schema()).await.unwrap();
    assert_eq!(response.meta.attempts, 1);
    let requests = server.received_requests().await.unwrap();
    let sent = &requests[0].headers;
    assert!(sent.get("x-goog-api-key").is_none());
    assert_eq!(
        sent.get("x-goog-user-project")
            .map(|value| value.to_str().unwrap()),
        quota
    );
    assert_eq!(source.fetches(), [TokenFetch::Cached]);
}

#[tokio::test]
async fn test_should_send_bearer_token_to_openai_without_google_headers() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/decisions"))
        .and(header("authorization", bearer(CACHED).as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_json(openai_body()))
        .expect(1)
        .mount(&server)
        .await;
    let endpoint = Endpoint::openai_decisions(&format!("{}/v1/decisions", server.uri())).unwrap();
    let source = Arc::new(Recording::default());
    let client = Client::for_endpoint(
        endpoint,
        Auth::token(source.clone(), None),
        "fixture-model".parse().unwrap(),
    )
    .unwrap();
    client.ask("ticket", &schema()).await.unwrap();
    let requests = server.received_requests().await.unwrap();
    let sent = &requests[0].headers;
    assert!(sent.get("x-goog-api-key").is_none());
    assert!(sent.get("x-goog-user-project").is_none());
    assert_eq!(source.fetches(), [TokenFetch::Cached]);
}

#[tokio::test]
async fn test_should_refresh_token_once_after_unauthorized() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(header("authorization", bearer(CACHED).as_str()))
        .respond_with(ResponseTemplate::new(401))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(header("authorization", bearer(FRESH).as_str()))
        .and(header("x-goog-user-project", "billing-project"))
        .respond_with(ResponseTemplate::new(200).set_body_json(gemini_body()))
        .expect(1)
        .mount(&server)
        .await;
    let source = Arc::new(Recording::default());
    // Retries disabled: the refresh is an authentication step, not a retry.
    let client = gemini(
        &server,
        Auth::token(source.clone(), Some(project())),
        RetryConfig::disabled(),
    );
    let response = client.ask("ticket", &schema()).await.unwrap();
    assert_eq!(response.meta.attempts, 2);
    assert_eq!(source.fetches(), [TokenFetch::Cached, TokenFetch::Refresh]);
}

#[tokio::test]
async fn test_should_not_refresh_more_than_once() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(401))
        .expect(2)
        .mount(&server)
        .await;
    let source = Arc::new(Recording::default());
    let client = gemini(
        &server,
        Auth::token(source.clone(), Some(project())),
        RetryConfig::default(),
    );
    assert!(matches!(
        client.ask("ticket", &schema()).await,
        Err(Error::Authentication)
    ));
    assert_eq!(source.fetches(), [TokenFetch::Cached, TokenFetch::Refresh]);
}

#[tokio::test]
async fn test_should_not_refresh_api_keys_after_unauthorized() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(401))
        .expect(1)
        .mount(&server)
        .await;
    let client = gemini(
        &server,
        Auth::ApiKey("fixture-key".into()),
        RetryConfig::default(),
    );
    assert!(matches!(
        client.ask("ticket", &schema()).await,
        Err(Error::Authentication)
    ));
}

#[rstest]
#[case(Arc::new(Recording::failing()) as Arc<dyn TokenSource>)]
#[case(Arc::new(Fixed("")) as Arc<dyn TokenSource>)]
#[case(Arc::new(Fixed("token with spaces")) as Arc<dyn TokenSource>)]
#[tokio::test]
async fn test_should_map_token_source_failures_without_sending(
    #[case] source: Arc<dyn TokenSource>,
) {
    let server = MockServer::start().await;
    let client = gemini(&server, Auth::token(source, None), RetryConfig::default());
    let error = client.ask("ticket", &schema()).await.unwrap_err();
    assert!(matches!(error, Error::TokenSource(_)), "{error:?}");
    assert!(!error.is_retryable());
    assert_eq!(error.to_string(), "token source failed");
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[test]
fn test_should_reject_conflicting_credentials_at_build() {
    let source: Arc<dyn TokenSource> = Arc::new(Recording::default());
    let conflicts = [
        Client::builder(Provider::Gemini)
            .api_key("key")
            .token_source(source.clone())
            .build(),
        Client::builder(Provider::Gemini)
            .api_key("key")
            .quota_project(project())
            .build(),
        Client::builder(Provider::OpenAi)
            .token_source(source.clone())
            .quota_project(project())
            .build(),
        Client::for_endpoint(
            Endpoint::openai_decisions("https://api.openai.com/v1/decisions").unwrap(),
            Auth::token(source.clone(), Some(project())),
            "fixture-model".parse().unwrap(),
        ),
    ];
    for result in conflicts {
        assert!(
            matches!(result, Err(Error::InvalidConfiguration(_))),
            "{result:?}"
        );
    }
    assert!(matches!(
        Client::builder(Provider::Gemini)
            .quota_project(project())
            .build(),
        Err(Error::MissingCredentials)
    ));
    for provider in [Provider::Gemini, Provider::OpenAi, Provider::OpenRouter] {
        assert!(
            Client::builder(provider)
                .token_source(source.clone())
                .build()
                .is_ok()
        );
    }
    let client = Client::builder(Provider::Gemini)
        .token_source(source)
        .quota_project(project())
        .build()
        .unwrap();
    assert_eq!(client.provider(), Some(Provider::Gemini));
    assert_eq!(client.model(), &Model::GeminiDecision1);
}

#[test]
fn test_should_redact_tokens_in_debug_output() {
    let source: Arc<dyn TokenSource> = Arc::new(Fixed("uniquely-sensitive-token"));
    let auth = Auth::token(source.clone(), Some(project()));
    let client = Client::builder(Provider::Gemini)
        .token_source(source)
        .quota_project(project())
        .build()
        .unwrap();
    // Auth holds only the source; tokens are fetched per attempt and never stored.
    for rendered in [format!("{auth:?}"), format!("{client:?}")] {
        assert!(!rendered.contains("Bearer"), "{rendered}");
    }
}
