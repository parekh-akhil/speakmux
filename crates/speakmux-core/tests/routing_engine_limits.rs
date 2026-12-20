//! The engine checks each target's limits before calling it: a target the
//! request is over is refused without a call, the refusal is in the trace
//! with no time, and the chain moves on.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use routing_fake::{
    FULL, Fake, effective, fail, id, ok, ordered, outcomes, providers, stt_chain, stt_request,
    tts_request,
};
use speakmux_core::config::{ChainKind, ChunkingConfig, FallbackConfig, load};
use speakmux_core::routing::chain::{Chain, GatewaySettings, ModelInfo, build_direct};
use speakmux_core::routing::health::State;
use speakmux_core::routing::limits::Limits;
use speakmux_core::routing::trace::ChainError;
use speakmux_core::speech::{AudioFormat, AudioInput, ErrorKind};
use tokio::time::Instant;

fn model(id: &str, kind: ChainKind, limits: Limits) -> ModelInfo {
    ModelInfo {
        id: id.to_owned(),
        kind,
        limits,
    }
}

fn at_most_bytes(max: u64) -> Limits {
    Limits {
        max_bytes: Some(max),
        ..Limits::default()
    }
}

/// The first target's `max_bytes` is below the clip and the second answers:
/// the first is not called, its refusal is in the trace with no time, and
/// it is not set aside, however often it is refused.
#[tokio::test(start_paused = true)]
async fn a_target_over_its_limit_is_refused_without_a_call() {
    let small = Fake::new("small", []);
    let large = Fake::new("large", [ok(), ok(), ok(), ok()]);
    let built = providers(&[("small", &[&small]), ("large", &[&large])])
        .with_model("small", model("m", ChainKind::Stt, at_most_bytes(3)));
    let chain = stt_chain(vec![ordered(&["small/m", "large/m"])], &effective(), &built);

    for _ in 0..4 {
        let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();

        assert_eq!(routed.value.text, "large");
        assert_eq!(
            outcomes(&routed.attempts),
            [
                ("small/m".to_owned(), "input_too_large"),
                ("large/m".to_owned(), "ok")
            ]
        );
        assert_eq!(routed.attempts[0].latency, Duration::ZERO);
        assert_eq!(
            chain.state(&id("small", 0, "m"), Instant::now()),
            State::Available
        );
    }
    assert_eq!(small.calls(), 0);
    assert_eq!(large.calls(), 4);
}

/// The limits belong to the model: another model of the same entry, with
/// no limits, is called.
#[tokio::test(start_paused = true)]
async fn limits_are_those_of_the_target_model_and_side() {
    let fake = Fake::new("fake", [ok(), ok()]);
    let built = providers(&[("p", &[&fake])])
        .with_model("p", model("m", ChainKind::Stt, at_most_bytes(3)))
        .with_model("p", model("n", ChainKind::Tts, at_most_bytes(3)));

    let chain = stt_chain(vec![ordered(&["p/m", "p/n"])], &effective(), &built);
    let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();

    assert_eq!(
        outcomes(&routed.attempts),
        [
            ("p/m".to_owned(), "input_too_large"),
            ("p/n".to_owned(), "ok")
        ]
    );
    assert_eq!(fake.seen()[0].model, "n");

    // A later `with_model` for the same model and side replaces the first.
    let relaxed = built.with_model("p", model("m", ChainKind::Stt, at_most_bytes(4)));
    let chain = stt_chain(vec![ordered(&["p/m"])], &effective(), &relaxed);
    let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();
    assert_eq!(outcomes(&routed.attempts), [("p/m".to_owned(), "ok")]);
}

#[tokio::test(start_paused = true)]
async fn a_wav_clip_whose_length_cannot_be_read_is_refused() {
    let measuring = Fake::new("measuring", []);
    let other = Fake::new("other", [ok()]);
    let clip_limit = Limits {
        max_clip_seconds: Some(600),
        ..Limits::default()
    };
    let built = providers(&[("measuring", &[&measuring]), ("other", &[&other])])
        .with_model("measuring", model("m", ChainKind::Stt, clip_limit));
    let chain = stt_chain(
        vec![ordered(&["measuring/m", "other/m"])],
        &effective(),
        &built,
    );

    // The clip of `stt_request` is four bytes, `RIFF`: no header to read.
    let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();

    assert_eq!(
        outcomes(&routed.attempts),
        [
            ("measuring/m".to_owned(), "unsupported_format"),
            ("other/m".to_owned(), "ok")
        ]
    );
    assert_eq!(measuring.calls(), 0);
}

/// When every target is refused nothing is called, and the request ends
/// with the refusal's own code and the refusals as its only attempts: one
/// for each written target, under its first key, however many keys its
/// entry has.
#[tokio::test(start_paused = true)]
async fn every_target_refused_ends_with_the_refusal() {
    let fakes: Vec<_> = (0..3).map(|_| Fake::new("f", [])).collect();
    let built = providers(&[("a", &[&fakes[0], &fakes[1]]), ("b", &[&fakes[2]])])
        .with_model("a", model("m", ChainKind::Stt, at_most_bytes(1)))
        .with_model("b", model("m", ChainKind::Stt, at_most_bytes(2)));
    let chain = stt_chain(
        vec![ordered(&["a/m"]), ordered(&["b/m"])],
        &effective(),
        &built,
    );

    let error = chain.transcribe(stt_request(), &FULL).await.unwrap_err();

    let ChainError::Refused { error: cause, .. } = &error else {
        panic!("{error:?}");
    };
    assert_eq!(cause.kind(), ErrorKind::InputTooLarge);
    assert_eq!(error.code(), "input_too_large");
    assert_eq!(
        outcomes(error.attempts()),
        [
            ("a/m".to_owned(), "input_too_large"),
            ("b/m".to_owned(), "input_too_large"),
        ]
    );
    assert!(
        error
            .attempts()
            .iter()
            .all(|attempt| attempt.latency.is_zero())
    );
    // The reason is the gateway's own, not a provider's message.
    for attempt in error.attempts() {
        assert_eq!(
            attempt.refusal(),
            Some("the audio is larger than this target's `max_bytes`")
        );
        assert_eq!(attempt.provider_message(), None);
    }
    assert!(fakes.iter().all(|fake| fake.calls() == 0));
}

/// A refusal goes to the fallback rule like any failure: with fallback off
/// the chain stops at the first refused target.
#[tokio::test(start_paused = true)]
async fn a_refusal_stops_the_chain_when_fallback_is_off() {
    let refused = Fake::new("refused", []);
    let other = Fake::new("other", []);
    let built = providers(&[("a", &[&refused]), ("b", &[&other])])
        .with_model("a", model("m", ChainKind::Stt, at_most_bytes(1)));
    let without_fallback = speakmux_core::config::Effective {
        fallback: FallbackConfig {
            enabled: false,
            ..effective().fallback
        },
        ..effective()
    };
    let chain = stt_chain(vec![ordered(&["a/m", "b/m"])], &without_fallback, &built);

    let error = chain.transcribe(stt_request(), &FULL).await.unwrap_err();

    let ChainError::Stopped { error: cause, .. } = &error else {
        panic!("{error:?}");
    };
    assert_eq!(cause.kind(), ErrorKind::InputTooLarge);
    assert_eq!(
        outcomes(error.attempts()),
        [("a/m".to_owned(), "input_too_large")]
    );
    assert_eq!((refused.calls(), other.calls()), (0, 0));
}

/// A refusal is not a call: when one target is refused and every other is
/// cooling down, no call was made, so the target whose cooldown ends
/// soonest is tried after all.
#[tokio::test(start_paused = true)]
async fn a_refusal_does_not_prevent_the_try_when_every_other_target_cools_down() {
    let refused = Fake::new("refused", []);
    let cooling = Fake::new("cooling", [fail(ErrorKind::Quota), ok()]);
    let built = providers(&[("a", &[&refused]), ("b", &[&cooling])])
        .with_model("a", model("m", ChainKind::Stt, at_most_bytes(1)));
    let chain = stt_chain(vec![ordered(&["a/m", "b/m"])], &effective(), &built);
    let first = chain.transcribe(stt_request(), &FULL).await.unwrap_err();
    assert_eq!(first.code(), "provider_quota");
    assert!(matches!(
        chain.state(&id("b", 0, "m"), Instant::now()),
        State::CoolingDown { .. }
    ));

    let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();

    assert_eq!(routed.value.text, "cooling");
    assert_eq!(
        outcomes(&routed.attempts),
        [
            ("a/m".to_owned(), "input_too_large"),
            ("b/m".to_owned(), "ok")
        ]
    );
    assert_eq!((refused.calls(), cooling.calls()), (0, 2));
}

const CHUNKING: &str = r#"
[providers.speaker]
kind = "openai_compatible"
base_url = "http://127.0.0.1:1/v1"
credentials = ["env:K"]

[server.auth]
enabled = false

[chains.speak]
kind = "tts"
deadline_ms = 1000

[[chains.speak.steps]]
targets = ["speaker/v"]
"#;

/// Over `max_chars`, text is spoken in pieces when `[chunking]` is on, as
/// it is by default, and refused when it is off.
#[tokio::test(start_paused = true)]
async fn chunking_comes_from_the_configuration() {
    let short = Limits {
        max_chars: Some(6),
        ..Limits::default()
    };
    // The fake's answers are not WAV, so the two pieces cannot be joined
    // (the last attempt): only the calls count here.
    let speaker = Fake::new("speaker", [ok(), ok()]);
    let built = providers(&[("speaker", &[&speaker])])
        .with_model("speaker", model("v", ChainKind::Tts, short));

    let on = load(CHUNKING, "config.toml").unwrap();
    assert!(on.chunking.enabled);
    let chain = Chain::from_config(&on, "speak", &built).unwrap();
    let error = chain.synthesize(tts_request(), &FULL).await.unwrap_err();
    assert_eq!(
        outcomes(error.attempts()),
        [
            ("speaker/v".to_owned(), "ok"),
            ("speaker/v".to_owned(), "ok"),
            ("speaker/v".to_owned(), "provider_error")
        ]
    );

    let off = load(
        &format!("{CHUNKING}\n[chunking]\nenabled = false\n"),
        "config.toml",
    )
    .unwrap();
    let chain = Chain::from_config(&off, "speak", &built).unwrap();
    let error = chain.synthesize(tts_request(), &FULL).await.unwrap_err();
    assert_eq!(
        outcomes(error.attempts()),
        [("speaker/v".to_owned(), "input_too_large")]
    );
    assert_eq!(speaker.calls(), 2);

    // A chain built from its table alone is given the switch.
    let table = &on.chains["speak"];
    let effective = on.effective("speak").unwrap();
    let alone = Chain::new(
        "speak",
        table,
        &effective,
        &built,
        Arc::new(GatewaySettings {
            chunking: ChunkingConfig {
                enabled: false,
                ..ChunkingConfig::default()
            },
            ..GatewaySettings::default()
        }),
    )
    .unwrap();
    let error = alone.synthesize(tts_request(), &FULL).await.unwrap_err();
    assert_eq!(error.attempts()[0].outcome, Err("input_too_large"));
}

/// A direct chain has the limits of the model it was built for, and the
/// chunking switch of the configuration.
#[tokio::test(start_paused = true)]
async fn a_direct_chain_has_the_limits_of_its_model() {
    let config = load(
        &format!("{CHUNKING}\n[chunking]\nenabled = false\n"),
        "config.toml",
    )
    .unwrap();
    let speaker = Fake::new("speaker", []);
    let built = providers(&[("speaker", &[&speaker])]);
    let short = Limits {
        max_chars: Some(3),
        ..Limits::default()
    };
    let listed = BTreeMap::from([(
        "speaker".to_owned(),
        vec![
            model("v", ChainKind::Tts, short),
            model("w", ChainKind::Stt, at_most_bytes(1)),
        ],
    )]);

    let direct = build_direct(&config, &built, &listed).unwrap();

    let speak = direct["speaker/v"].get(ChainKind::Tts).unwrap();
    let error = speak.synthesize(tts_request(), &FULL).await.unwrap_err();
    assert_eq!(error.attempts()[0].outcome, Err("input_too_large"));
    let listen = direct["speaker/w"].get(ChainKind::Stt).unwrap();
    let error = listen.transcribe(stt_request(), &FULL).await.unwrap_err();
    assert_eq!(error.attempts()[0].outcome, Err("input_too_large"));
    assert_eq!(speaker.calls(), 0);
}

/// A refusal message is fixed text: nothing of the request, and the same
/// for every request.
#[tokio::test(start_paused = true)]
async fn a_refusal_repeats_nothing_of_the_request() {
    let refused = Fake::new("refused", []);
    let built = providers(&[("a", &[&refused])])
        .with_model("a", model("m", ChainKind::Stt, at_most_bytes(1)));
    let chain = stt_chain(vec![ordered(&["a/m"])], &effective(), &built);
    let marked = speakmux_core::speech::SttRequest {
        prompt: Some("zq-marker".to_owned()),
        audio: AudioInput {
            bytes: Bytes::from_static(b"zq-marker"),
            format: AudioFormat::Mp3,
        },
        ..stt_request()
    };

    let error = chain.transcribe(marked, &FULL).await.unwrap_err();

    let printed = format!("{error} {error:?}");
    assert!(!printed.contains("zq-marker"), "{printed}");
}
