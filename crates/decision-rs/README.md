# decision-rs

Typed decisions for OpenAI Decisions, Google Gemini Decisions, OpenRouter Jev,
TypeSafe System One and Cloudflare Workers AI Clef.
Declare questions once and select a provider when constructing the client. The
same business types, acceptance methods and error categories work on every backend.

```toml
[dependencies]
decision-rs = "0.8.0"
tokio = { version = "1", features = ["rt-multi-thread", "macros"] }
```

Import the library as `decision_rs`; derive helper attributes use `#[decision(...)]`.
Requires Rust 1.99 or later, edition 2024.

```rust,no_run
use decision_rs::{Choice, ChoiceOptions, Client, Decision, Outcome, Predicate, Probability};

#[derive(Debug, Decision)]
struct Triage {
    /// Does the ticket describe a product defect?
    #[decision(yes = "Describes broken product behavior.",
          no = "Requests information or a new feature.")]
    defect: Predicate,
    /// Which team should help?
    team: Outcome<Choice<Team>>,
}

#[derive(Debug, ChoiceOptions)]
enum Team {
    /// Payments, invoices and refunds.
    Billing,
    /// Product failures and technical support.
    Technical,
}

async fn triage(key: String) -> Result<(), decision_rs::Error> {
    let client = Client::openai(key)?;
    // Client::gemini(key)?, Client::openrouter(key)? and Client::typesafe(key)?
    // use the same schema.
    let answer: Triage = client.decide("The screen arrived broken.").await?;
    let gate = Probability::try_from(0.9)?;
    if answer.defect.is_yes(gate) {
        match answer.team {
            Outcome::Answered(team) => { let accepted = team.accept(gate); }
            Outcome::Refused(refusal) => { let question = refusal.key(); }
        }
    }
    Ok(())
}
```

- `Predicate`: probability that a condition is true.
- `Choice<T>`: selected enum variant, a complete distribution when available, and
  separately reported native confidence.
- `Score<T>`: continuous position on ordered levels; nearest rounds half upwards.
- `Outcome<T>`: explicitly answered or refused. Required fields instead return
  `Error::Refused`, retaining response accounting.

`Choice::accept` uses the selected option's probability. Use
`accept_confidence` to gate on native confidence. Statistics omitted by a backend
remain unavailable; weighted sampling returns `StatisticsUnavailable` when needed.
Model calibration can differ, so evaluate thresholds for each model.

`Input::json(&object)` serializes canonical compact JSON text identically for every
backend. `Input::with_image(Image::try_from(bytes)?)` attaches PNG, JPEG or WebP
evidence (type sniffed from the bytes, at most 16 images and 16 MiB) for OpenAI and
Gemini; other providers return `Error::ImagesUnsupported` before sending.
`Input::digest()` covers text and images for cache keys. Runtime schemas use `Questions::builder`; `Client::ask` returns checked,
declaration-ordered answers and metadata. No provider wire types enter business code.

Set `DECISION_PROVIDER=openai|gemini|openrouter|typesafe|cloudflare` and either `DECISION_API_KEY` or the matching
`OPENAI_API_KEY`, `GEMINI_API_KEY`, `OPENROUTER_API_KEY`, `TYPESAFE_API_KEY`, or `CLOUDFLARE_API_TOKEN`.
Cloudflare also requires `CLOUDFLARE_ACCOUNT_ID`. With no provider, exactly
one provider-specific key is required. Multiple keys or an unassigned generic key
produce an ambiguity error. `DECISION_MODEL` optionally overrides the provider-aware default.

| Provider | Default model |
|---|---|
| OpenAI | `gpt-6-luna` |
| Gemini | `gemini-decision-1` |
| OpenRouter | `typesafe/jev-1.14` |
| TypeSafe | `jev-1.14.0` |
| Cloudflare | `clef` |

Jev defaults are pinned to 1.14. Select `Model::Jev113` explicitly to retain
1.13, or `Model::JevLatest` to follow releases. Re-evaluate model-specific thresholds
when switching versions. Jev 1.14 uses the existing text/JSON decision interface.

For Clef, construct `Client::cloudflare(account_id.parse()?, token)?` or use
`Client::builder(Provider::Cloudflare).cloudflare_account(account).api_key(token)`.
Select `Model::ClefFlash` or `Model::ClefOmni` explicitly; the SDK supports text and
canonical JSON for all three. Model overrides change both URL and body atomically.
Cloudflare can truncate long state to its token window: SDK byte limits do not
ensure complete evidence. Evaluate each model's thresholds independently.

For Gemini, `Client::gemini(key)?` sends the key as `x-goog-api-key` to the v1beta
Decisions endpoint. The SDK sends text, canonical JSON and images; audio, video and
PDF input are not exposed.
Gemini reports no model name, so `ResponseMeta::returned_model` is `None` there and
`Some` on every other provider.

Gemini also runs keyless: `Client::builder(Provider::Gemini).token_source(source).quota_project(project)`
sends a short-lived OAuth access token as `Authorization: Bearer` and bills
`x-goog-user-project`, never `x-goog-api-key`. `source` is your `Arc<dyn TokenSource>`
adapter over any identity library (for example workload identity federation); the SDK
fetches a token per attempt, refreshes once after HTTP 401 and depends on no Google crate.
Token sources also work for other providers and custom `Endpoint`s via `Auth::token`.

Clients freeze provider, model and credentials together. `Client::builder` accepts
validated runtime settings and an SDK-controlled `HttpClient` pool that can be
shared across clients. Custom deployments declare a full `Endpoint` URL, protocol,
`Auth` and explicit custom model. Redirects and hidden HTTP retries are disabled.

Network deadlines include queueing, body reads and backoff. Retries cover connection
establishment failures, transient 429 and 500/502/503/504, never exhausted quota or
ambiguous failures after sending. Evidence, schemas, bodies and concurrency are bounded.

| Feature | Default | Purpose |
|---|---|---|
| `derive` | yes | Decision and enum derives |
| `retry` | yes | Explicit bounded retry; deadlines remain enabled without it |
| `rustls-tls` | yes | rustls with aws-lc-rs |
| `batch` | no | Bounded, ordered batches with individual errors |
| `yaml` | no | Strict budgeted YAML configuration and version 2 case files |

[Quickstart](https://github.com/tyrchen/decision-rs/blob/master/docs/quickstart.md) · [Primitives](https://github.com/tyrchen/decision-rs/blob/master/docs/primitives.md) ·
[Thresholds](https://github.com/tyrchen/decision-rs/blob/master/docs/thresholds.md) · [Cases](https://github.com/tyrchen/decision-rs/blob/master/docs/cases.md) ·
[0.4 migration](https://github.com/tyrchen/decision-rs/blob/master/docs/migration-v0.4.md) · [Design](https://github.com/tyrchen/decision-rs/blob/master/specs/unified-decision-backends-design.md)

Run `make build`, `make test`, `make lint`, `make feature-check`, `make audit`, and
`make publish-check` for the release gates. `make test-live` requires all five
provider credentials plus the Cloudflare account and can incur API charges; individual provider filters are
shown in the quickstart. `make test-live-jev` checks pinned 1.14 and the rolling alias;
`make test-live-cloudflare` runs only the three Clef models; `make test-live-gemini` runs Gemini and
`make test-live-gemini-token` runs keyless Gemini (`GEMINI_ACCESS_TOKEN`, `GEMINI_QUOTA_PROJECT`).
The nine examples cover typed/dynamic questions, thresholds,
sampling, batches, custom endpoints and case files.
