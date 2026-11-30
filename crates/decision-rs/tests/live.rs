//! Opt-in hosted protocol smoke tests. Credentials select a provider explicitly.

use std::sync::Arc;

use decision_rs::{
    Answer, Choice, ChoiceOptions, Client, Decision, Distribution, Image, ImageDetail, Input,
    Model, Outcome, Predicate, Provider, RequestOptions, Score, ScoreLevels, TokenFetch,
    TokenFuture, TokenSource,
};
use rstest::rstest;
use secrecy::SecretString;

#[derive(Debug, ChoiceOptions)]
enum Team {
    /// Payments and refunds.
    Billing,
    /// Product failures.
    Technical,
}
#[derive(Debug, ScoreLevels)]
enum Urgency {
    /// Can wait for regular support.
    Low,
    /// Immediate support is required.
    High,
}
#[derive(Debug, Decision)]
struct Review {
    /// Does the customer describe a defective product?
    defect: Outcome<Predicate>,
    /// Does the customer explicitly request a refund?
    #[decision(
        yes = "Explicitly requests money back.",
        no = "Does not request money back."
    )]
    refund: Outcome<Predicate>,
    /// Which team should help?
    team: Outcome<Choice<Team>>,
    /// How urgent is this request?
    urgency: Outcome<Score<Urgency>>,
}
#[rstest]
#[case(Provider::OpenAi, "OPENAI_API_KEY")]
#[case(Provider::OpenRouter, "OPENROUTER_API_KEY")]
#[case(Provider::TypeSafe, "TYPESAFE_API_KEY")]
#[case(Provider::Gemini, "GEMINI_API_KEY")]
#[tokio::test]
#[ignore = "requires a selected hosted credential; may incur API charges"]
async fn test_should_accept_hosted_protocol(#[case] provider: Provider, #[case] key_name: &str) {
    check_hosted_model(provider, key_name, Model::Default).await;
}

#[rstest]
#[case(Provider::OpenRouter, "OPENROUTER_API_KEY", Model::Jev114)]
#[case(Provider::OpenRouter, "OPENROUTER_API_KEY", Model::JevLatest)]
#[case(Provider::TypeSafe, "TYPESAFE_API_KEY", Model::Jev114)]
#[case(Provider::TypeSafe, "TYPESAFE_API_KEY", Model::JevLatest)]
#[tokio::test]
#[ignore = "requires a selected Jev provider credential; may incur API charges"]
async fn test_should_accept_jev_114_protocol(
    #[case] provider: Provider,
    #[case] key_name: &str,
    #[case] model: Model,
) {
    check_hosted_model(provider, key_name, model).await;
}

/// A pre-minted access token from the environment; it cannot refresh.
#[derive(Debug)]
struct EnvironmentToken(SecretString);
impl TokenSource for EnvironmentToken {
    fn token(&self, _fetch: TokenFetch) -> TokenFuture<'_> {
        let token = self.0.clone();
        Box::pin(async move { Ok(token) })
    }
}

/// Keyless Gemini: OAuth Bearer token billed to a quota project, no API key.
#[tokio::test]
#[ignore = "requires GEMINI_ACCESS_TOKEN and GEMINI_QUOTA_PROJECT; may incur API charges"]
async fn test_should_accept_gemini_access_token() {
    let token = std::env::var("GEMINI_ACCESS_TOKEN").expect("access token required");
    let project = std::env::var("GEMINI_QUOTA_PROJECT")
        .expect("quota project required")
        .parse()
        .unwrap();
    let client = Client::builder(Provider::Gemini)
        .token_source(Arc::new(EnvironmentToken(token.into())))
        .quota_project(project)
        .build()
        .unwrap();
    let result = client
        .decide_with::<Review>(
            RequestOptions::new("The screen arrived broken. Please refund me.").unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(result.meta.provider, Some(Provider::Gemini));
    assert_eq!(result.meta.wire_model, "gemini-decision-1");
    assert_eq!(result.meta.attempts, 1);
    assert!(result.meta.usage.input_tokens > 0);
    assert!(matches!(result.value.defect, Outcome::Answered(_)));
    assert!(matches!(result.value.refund, Outcome::Answered(_)));
    assert!(matches!(result.value.team, Outcome::Answered(_)));
    assert!(matches!(result.value.urgency, Outcome::Answered(_)));
    println!(
        "keyless Gemini: defect={:?} refund={:?} team={:?} urgency={:?} input_tokens={} \
         latency_ms={}",
        result.value.defect,
        result.value.refund,
        result.value.team,
        result.value.urgency,
        result.meta.usage.input_tokens,
        result.meta.latency.as_millis(),
    );
}

async fn check_hosted_model(provider: Provider, key_name: &str, model: Model) {
    let key = std::env::var(key_name).expect("selected provider credential is required");
    let client = Client::builder(provider)
        .api_key(key)
        .model(model)
        .build()
        .unwrap();
    let result = client
        .decide_with::<Review>(
            RequestOptions::new("The screen arrived broken. Please refund me.").unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(result.meta.provider, Some(provider));
    assert_eq!(&result.meta.resolved_model, client.model());
    if client.model() == &Model::Jev114 {
        assert!(
            result
                .meta
                .returned_model
                .as_deref()
                .is_some_and(|model| model.contains("jev-1.14"))
        );
    }
    // Gemini reports no model; every other hosted protocol must.
    assert_eq!(
        result.meta.returned_model.is_some(),
        provider != Provider::Gemini
    );
    assert!(matches!(result.value.defect, Outcome::Answered(_)));
    assert!(matches!(result.value.refund, Outcome::Answered(_)));
    assert!(matches!(result.value.team, Outcome::Answered(_)));
    assert!(matches!(result.value.urgency, Outcome::Answered(_)));
}

#[derive(Debug, ChoiceOptions)]
enum Hue {
    /// The frame is mostly red.
    Red,
    /// The frame is mostly green.
    Green,
    /// The frame is mostly blue.
    Blue,
}
#[derive(Debug, Decision)]
struct FrameCheck {
    /// Is the attached frame a single flat color with no text or objects?
    flat: Outcome<Predicate>,
    /// Which color fills the attached frame?
    hue: Outcome<Choice<Hue>>,
}

/// Explicitly opt-in: one tiny synthetic frame per provider.
#[rstest]
#[case(Provider::OpenAi, "OPENAI_API_KEY")]
#[case(Provider::Gemini, "GEMINI_API_KEY")]
#[tokio::test]
#[ignore = "requires a selected image-capable credential; may incur API charges"]
async fn test_should_accept_image_evidence(#[case] provider: Provider, #[case] key_name: &str) {
    let key = std::env::var(key_name).expect("selected provider credential is required");
    let client = Client::builder(provider).api_key(key).build().unwrap();
    let frame = Image::try_from(&include_bytes!("fixtures/red-frame.png")[..])
        .unwrap()
        .with_detail(ImageDetail::Low);
    let input = Input::try_from("A rendered video frame for review.")
        .unwrap()
        .with_image(frame)
        .unwrap();
    let result = client
        .decide_with::<FrameCheck>(RequestOptions::new(&input).unwrap())
        .await
        .unwrap();
    let Outcome::Answered(hue) = result.value.hue else {
        panic!("hue refused");
    };
    assert!(matches!(hue.value(), Hue::Red));
    assert!(matches!(result.value.flat, Outcome::Answered(_)));
    assert!(result.meta.usage.input_tokens > 0);
}

/// Explicitly opt-in: synthetic inputs only; three Workers AI models incur charges.
#[rstest]
#[case(Model::Clef)]
#[case(Model::ClefFlash)]
#[case(Model::ClefOmni)]
#[tokio::test]
#[ignore = "requires CLOUDFLARE_API_TOKEN and CLOUDFLARE_ACCOUNT_ID; incurs API charges"]
async fn test_should_accept_cloudflare_clef_protocol(#[case] model: Model) {
    let token = std::env::var("CLOUDFLARE_API_TOKEN").expect("Cloudflare token required");
    let account = std::env::var("CLOUDFLARE_ACCOUNT_ID")
        .expect("Cloudflare account required")
        .parse()
        .unwrap();
    let client = Client::builder(Provider::Cloudflare)
        .cloudflare_account(account)
        .api_key(token)
        .model(model.clone())
        .build()
        .unwrap();
    let inputs = [
        Input::try_from("The screen arrived broken. Please refund me.").unwrap(),
        Input::try_from("屏幕收到时已经损坏，请退款。").unwrap(),
        Input::json(&serde_json::json!({"ticket":"Refund for broken screen", "urgent":true}))
            .unwrap(),
    ];
    for input in inputs {
        let result = client
            .ask(input, Review::questions().unwrap())
            .await
            .unwrap();
        assert_eq!(result.meta.provider, Some(Provider::Cloudflare));
        assert_eq!(result.meta.resolved_model, model);
        assert_eq!(result.meta.wire_model, model.to_string());
        assert_eq!(
            result.meta.routing_model,
            Some(format!("@cf/cloudflare/{model}"))
        );
        assert!(
            result
                .meta
                .returned_model
                .as_deref()
                .is_some_and(|model| !model.is_empty())
        );
        assert!(result.meta.usage.input_tokens > 0);
        for (_, answer) in result.answers.iter() {
            match answer {
                Answer::Predicate(p) => assert!((0.0..=1.0).contains(&p.probability().get())),
                Answer::Choice(c) => {
                    assert!(matches!(c.probabilities(), Distribution::Reported(_)))
                }
                Answer::Score(s) => assert!(matches!(s.probabilities(), Distribution::Reported(_))),
                _ => panic!("synthetic smoke requires answered questions"),
            }
        }
        Review::from_answers(&result.answers).unwrap();
    }
    let override_model = if model == Model::ClefFlash {
        Model::ClefOmni
    } else {
        Model::ClefFlash
    };
    let result = client
        .decide_with::<Review>(
            RequestOptions::new("Refund the broken screen.")
                .unwrap()
                .model(override_model.clone()),
        )
        .await
        .unwrap();
    assert_eq!(result.meta.resolved_model, override_model);
    assert_eq!(
        result.meta.routing_model,
        Some(format!("@cf/cloudflare/{override_model}"))
    );
    let restored = client
        .decide_with::<Review>(RequestOptions::new("Refund the broken screen.").unwrap())
        .await
        .unwrap();
    assert_eq!(restored.meta.resolved_model, model);
    assert_eq!(client.model(), &model);
}
