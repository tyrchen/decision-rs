# Quickstart

Add `decision-rs = "0.8.0"` and Tokio with `macros` and
`rt-multi-thread`. Rust 1.99 and edition 2024 are required. Default features include
derives, bounded retry and rustls with aws-lc-rs.

```rust,no_run
use decision_rs::{Client, Decision, Predicate, RequestOptions};

#[derive(Debug, Decision)]
struct Review {
    /// Does the customer request a refund?
    refund: Predicate,
}

async fn review(key: String) -> Result<(), decision_rs::Error> {
    let client = Client::openai(key)?;
    let answer = client.decide_with::<Review>(RequestOptions::new("Please refund me.")?).await?;
    let probability = answer.value.refund.probability().get();
    let tokens = answer.meta.usage.input_tokens;
    Ok(())
}
```

Replace only the constructor with `Client::openrouter` or `Client::typesafe` to use
Jev, or `Client::gemini` to use Gemini Decisions. `Client::new(provider, key)`
supports runtime selection for those providers;
Cloudflare additionally needs an account (see below). Known incompatible
model/provider combinations fail before sending; custom IDs are sent unchanged
except on Cloudflare, which accepts only the three known Clef models.
`Model::Default` resolves to Luna for OpenAI, `GeminiDecision1` for Gemini, Jev114
for either Jev provider, and Clef for Cloudflare.

Jev providers default to the pinned `Model::Jev114`: `typesafe/jev-1.14` on
OpenRouter and `jev-1.14.0` on TypeSafe. These IDs follow the
[OpenRouter guide](https://openrouter.ai/docs/guides/community/jev) and
[TypeSafe model reference](https://docs.typesafe.ai/models), checked on 2026-10-25.
Select a version explicitly with the builder or `DECISION_MODEL`:

```rust,no_run
# fn setup(key: String) -> Result<(), decision_rs::Error> {
use decision_rs::{Client, Model, Provider};
let client = Client::builder(Provider::OpenRouter)
    .api_key(key)
    .model(Model::Jev114)
    .build()?;
# Ok(())
# }
```

`jev-1.14`, `jev-1.14.0`, and `typesafe/jev-1.14` all parse as `Model::Jev114`;
serialization uses `jev-1.14`. Use `Model::Jev113` (or `DECISION_MODEL=jev-1.13`)
to retain the previous calibration, and evaluate thresholds before adopting 1.14.
`Model::JevLatest` remains an explicit rolling alias. This SDK supports Jev 1.14
through its existing text/JSON input and Predicate, Choice, and Score questions;
image assets, Box questions and the long-context opt-in are not exposed.

For environment construction, set `DECISION_PROVIDER` and the matching provider key or
`DECISION_API_KEY`. Without an explicit provider, exactly one provider-specific key can
be inferred. Generic keys require a provider; invalid present values are errors.

```sh
export DECISION_PROVIDER=openai
# Load OPENAI_API_KEY through your environment or secret manager.
cargo run --example 03_multi_question_decision
cargo run --example 07_batch_concurrent --features batch
cargo run --example 09_cases_from_file --features batch,yaml -- cases.yaml
cargo run --example 10_image_evidence -- frame.png
```

Secret-free YAML configuration requires the `yaml` feature:

```yaml
provider: openai
model: default
timeoutMs: 10000
maxInflight: 64
retry:
  maxAttempts: 3
  initialBackoffMs: 200
  maxBackoffMs: 2000
thresholds:
  refund: 0.9
```

Use `Config::from_yaml_str(text)?` followed by `Client::from_config(config, key)?`.
Unknown/duplicate keys, aliases, invalid thresholds and out-of-range settings are
rejected. `Settings` also works with `Client::builder(provider)`.

```rust,no_run
# fn setup() -> Result<(), decision_rs::Error> {
use decision_rs::{Auth, Client, Endpoint, HttpClient, Provider};
let http = HttpClient::new()?;
let hosted = Client::builder(Provider::OpenAi).api_key("application-loaded-key").http(http.clone()).build()?;
let endpoint = Endpoint::system_one("http://127.0.0.1:8080/v1/systemone")?;
let local = Client::for_endpoint(endpoint, Auth::None, "local-model".parse()?)?;
# Ok(())
# }
```

Custom URLs are complete endpoints: no path rewriting, credentials, query or
fragment. HTTP requires a literal loopback IP; other deployments use HTTPS.
`HttpClient` disables redirects and implicit retries, and clones share the pool.
Client clones additionally share concurrency permits.

Opt-in live smoke tests require the selected credential and may incur charges:

```sh
cargo test --test live --all-features test_should_accept_hosted_protocol::case_1 -- --ignored --exact # OpenAI
cargo test --test live --all-features test_should_accept_hosted_protocol::case_2 -- --ignored --exact # OpenRouter
cargo test --test live --all-features test_should_accept_hosted_protocol::case_3 -- --ignored --exact # TypeSafe
make test-live-gemini # Gemini Decisions; GEMINI_API_KEY required
make test-live-gemini-token # Keyless Gemini; GEMINI_ACCESS_TOKEN and GEMINI_QUOTA_PROJECT required
make test-live-images # One synthetic frame to OpenAI and Gemini; both keys required
make test-live-jev # Pinned 1.14 and rolling alias on both Jev providers
make test-live-cloudflare # All three Clef models; token and account required
```

See [primitives](primitives.md), [thresholds](thresholds.md), [cases](cases.md),
and [migration](migration-v0.4.md).

## Gemini Decisions

Use a Gemini API key from Google AI Studio. The SDK targets
`POST https://generativelanguage.googleapis.com/v1beta/decisions` with
`gemini-decision-1` and sends the key as `x-goog-api-key` (never as a Bearer token,
which Google reserves for OAuth):

```rust,no_run
# async fn run(key: String) -> Result<(), decision_rs::Error> {
use decision_rs::{Client, Decision, Predicate, Probability};

#[derive(Debug, Decision)]
struct Return {
    /// Is the customer reporting a product defect?
    #[decision(yes = "The product itself is broken or faulty.",
          no = "Preference, sizing, shipping, or pricing complaint.")]
    defect: Predicate,
}

let client = Client::gemini(key)?;
let answer: Return = client.decide("The mug arrived cracked.").await?;
// Gemini reports yes/no probabilities inside 0.01..=0.99; gate inside that range.
let accepted = answer.defect.is_yes(Probability::try_from(0.9)?);
# Ok(())
# }
```

Set `DECISION_PROVIDER=gemini` with `GEMINI_API_KEY` (or `DECISION_API_KEY`) for
environment construction, or `provider: gemini` in YAML. `Endpoint::gemini_decisions(url)`
targets a proxy or gateway that speaks the same protocol.

Behavior specific to Gemini:

- Input is the SDK's text or canonical JSON, plus any attached images (see
  [Image evidence](#image-evidence)). Audio, video and PDF blocks are supported by
  the model but not exposed by this SDK.
- The response carries no model name or response ID: `returned_model` and
  `response_id` are `None`. Output tokens are always 0, and cost is never reported.
- Input blocked by Google's content filters returns
  `Error::InvalidInput("upstream content filter blocked input")`. An invalid key,
  which Google reports as HTTP 400, maps to `Error::Authentication`. Daily quota
  exhaustion maps to `QuotaExceeded`. Other 429 responses are retried after the
  server's `Retry-After` or `RetryInfo` delay when it fits in the request deadline;
  otherwise the call returns `Error::RateLimited` with that delay at once.
- Documented responses round probabilities to as few as two decimals. The codec
  tolerates that rounding but still rejects missing, unknown or clearly
  unnormalized entries.

See the [research record](research/gemini-decisions.md) for sources and evidence limits.

### Keyless Gemini (OAuth access tokens)

Gemini Decisions also accepts a short-lived OAuth access token instead of an API key.
Implement `TokenSource` over your identity library (workload identity federation, a
service account, a metadata server) and name the project Google bills:

```rust,no_run
# fn setup() -> Result<(), decision_rs::Error> {
use std::sync::Arc;
use decision_rs::{Client, Provider, TokenFetch, TokenFuture, TokenSource};

#[derive(Debug)]
struct Federated; // wraps your credential, which caches and refreshes
impl TokenSource for Federated {
    fn token(&self, fetch: TokenFetch) -> TokenFuture<'_> {
        Box::pin(async move {
            // TokenFetch::Refresh follows an HTTP 401: bypass any cached token.
            let _ = fetch;
            Ok(decision_rs::SecretString::from("ya29.from-your-identity-library"))
        })
    }
}

let client = Client::builder(Provider::Gemini)
    .token_source(Arc::new(Federated))
    .quota_project("my-gcp-project".parse()?)
    .build()?;
# Ok(())
# }
```

- Each HTTP attempt fetches a token with `TokenFetch::Cached` and sends
  `Authorization: Bearer <token>` plus `x-goog-user-project`; `x-goog-api-key` is never sent.
  Token fetches count against the request deadline.
- On HTTP 401 the SDK fetches once more with `TokenFetch::Refresh` and repeats that attempt
  once, outside the retry budget. A second 401 returns `Error::Authentication`.
- A failing source, or a token that is empty, longer than 8 KiB or not visible ASCII, returns
  `Error::TokenSource` without sending the attempt; it is not retried.
- `token_source` and `api_key` are mutually exclusive, and `quota_project` requires a
  token source and the Gemini protocol: `build` rejects other combinations with
  `Error::InvalidConfiguration`. Without a quota project Google bills the token's own project.
- Other providers and custom endpoints accept tokens too (`Auth::token(source, None)`), always
  as `Authorization: Bearer`.
- Header values are marked sensitive, `Debug` never prints tokens, and the SDK depends on no
  Google crate.
- `make test-live-gemini-token` runs the hosted smoke test with `GEMINI_ACCESS_TOKEN` and
  `GEMINI_QUOTA_PROJECT`.

## Image evidence

Attach PNG, JPEG or WebP images to the text evidence. The SDK sniffs the media
type from the bytes (a caller cannot declare it), so a mislabeled or unsupported
file fails locally with `Error::InvalidInput`:

```rust,no_run
# async fn run(key: String, png: Vec<u8>) -> Result<(), decision_rs::Error> {
use decision_rs::{
    Choice, ChoiceOptions, Client, Decision, Image, ImageDetail, Input, Predicate, RequestOptions,
};

#[derive(Debug, ChoiceOptions)]
enum Composition {
    /// Balanced, readable layout.
    Full,
    /// Mostly empty space.
    Sparse,
    /// Too many competing elements.
    Crowded,
}

#[derive(Debug, Decision)]
struct FrameReview {
    /// Does the frame visibly show the narrated line?
    shows_line: Predicate,
    /// How full is the frame?
    composition: Choice<Composition>,
}

let client = Client::openai(key)?; // or Client::gemini(key)?
let frame = Image::try_from(png)?.with_detail(ImageDetail::Low);
let input = Input::try_from(
    "Narration: \"Revenue doubled in Q3.\"\nIntended picture: a rising bar chart.",
)?
.with_image(frame)?;
let cache_key = input.digest().to_string(); // text + every image, in order
let review = client.decide_with::<FrameReview>(RequestOptions::new(&input)?).await?;
let usage = &review.meta.usage; // input_tokens, output_tokens, cached_tokens
# Ok(())
# }
```

- Limits: text stays required (at most 1 MiB); at most `MAX_IMAGES` (16) images,
  `MAX_IMAGE_BYTES` (8 MiB) each and `MAX_TOTAL_IMAGE_BYTES` (16 MiB) in total.
  `Settings::limits.image_bytes` lowers the per-call total; `request_bytes` bounds
  the request excluding inline image payloads.
- Encoding: OpenAI receives one user message with an `input_text` part followed by
  `input_image` data URLs; Gemini receives a `text` block followed by `image` blocks
  with base64 `data` and `mime_type`. `ImageDetail::Low`/`High` map to OpenAI
  `detail` and Gemini `resolution`; `Auto` sends neither. Text-only inputs keep the
  plain string `input` on both protocols.
- Support: `Provider::accepts_images()` is true for OpenAI and Gemini. Jev
  (OpenRouter, TypeSafe), Cloudflare Clef and their custom endpoints return
  `Error::ImagesUnsupported` before any network call. Case files remain text/JSON.
- Accounting: `ResponseMeta` reports provider-counted tokens (image tokens are part
  of `input_tokens`), `cached_tokens`, the sent `wire_model` and, on OpenAI, the
  `returned_model`. `decide_all_with` (feature `batch`) keeps this metadata for every
  item of a batch.
- Equal digests mean equal text, image bytes, order and detail. Use the digest, not
  the text alone, for caching or deduplication.

Run `make test-live-images` with `OPENAI_API_KEY` or `GEMINI_API_KEY` to send one
tiny synthetic frame to each provider.

## Cloudflare-hosted Clef

Use a Workers AI API token and your 32-character hexadecimal account ID. The
account is separate from the secret token. Load both through your application or
secret manager; constructors never read the environment implicitly.

```rust,no_run
# fn setup(account_id: &str, token: String) -> Result<(), decision_rs::Error> {
use decision_rs::{Client, CloudflareAccountId, Model, Provider};
let account = CloudflareAccountId::try_from(account_id)?;
let client = Client::builder(Provider::Cloudflare)
    .cloudflare_account(account)
    .api_key(token)
    .model(Model::ClefFlash)
    .build()?;
# Ok(())
# }
```

`Client::cloudflare(account, token)?` selects Clef. `Client::new(Cloudflare, token)`
fails because it cannot supply an account. Available variants are `Clef`,
`ClefFlash`, and `ClefOmni`; their short names are `clef`, `clef-flash`, and
`clef-omni`. Parsing also accepts the corresponding full `@cf/cloudflare/...`
identifiers. The SDK sends the full ID in the route and the short name in the
body. `RequestOptions::model` overrides both for one call without changing clones.
Other Workers AI models and custom hosted IDs are rejected locally.

For `Client::from_env()`, select `DECISION_PROVIDER=cloudflare`, load
`CLOUDFLARE_API_TOKEN` (or `DECISION_API_KEY`) and `CLOUDFLARE_ACCOUNT_ID`, and optionally
set `DECISION_MODEL=clef-flash`. Without a provider, a sole Cloudflare token selects
Cloudflare but still requires the account; an account alone never selects a provider.
The SDK does not read the `CLOUDFLARE_AUTH_TOKEN` name used in some upstream examples.

```yaml
provider: cloudflare
cloudflareAccountId: "0123456789abcdef0123456789abcdef" # Replace with your account
model: clef-flash
timeoutMs: 10000
```

Load with `Config::from_yaml_str` and `Client::from_config(config, token)`, or use
`Config::cloudflare(account)` programmatically. Account IDs on other providers,
null/invalid account IDs, and secrets in YAML are rejected.

All three models accept text and canonical JSON through this SDK. Media input is
not exposed. Workers AI may truncate long state; byte limits are not token limits
and do not prove that every piece of evidence was processed. Model aliases may
change weights. `wire_model` records the body selector, `routing_model` the full
path model ID, and `returned_model` the server's actual model field. Cost remains
unavailable unless reported by the service. Native confidence is preserved and
must not be substituted for event probability.

For user-hosted Clef, use an actual joint-head-aware System One server:

```rust,no_run
# fn setup() -> Result<(), decision_rs::Error> {
use decision_rs::{Auth, Client, Endpoint};
let endpoint = Endpoint::clef_system_one("http://127.0.0.1:30000/v1/systemone")?;
let client = Client::for_endpoint(endpoint, Auth::None, "Cloudflare/clef".parse()?)?;
# Ok(())
# }
```

This endpoint expects the bare System One response and applies Clef rounding
bounds; it does not require a Cloudflare account. The checkpoint ID stays a custom
model. The short `clef`, `clef-flash`, and `clef-omni` names are now reserved hosted
aliases; custom deployments should use their checkpoint ID or another server alias. A normal chat-completions server is insufficient. The
[SGLang Clef cookbook](https://docs.sglang.io/cookbook/autoregressive/Cloudflare/clef)
covers Clef/Flash; verify serving version, image digest, effective context and
confidence semantics separately. Omni deployment is not established by that guide.
See the [research record](research/cloudflare-clef.md) for sources and evidence limits.
