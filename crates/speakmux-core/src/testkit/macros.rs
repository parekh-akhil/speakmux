//! `provider_conformance!` and the helper macros it expands to.

/// Generates a provider's conformance tests: one `#[test]` per capability the
/// provider lists.
///
/// Call it in the provider's `tests.rs`:
///
/// ```ignore
/// speakmux_core::provider_conformance! {
///     provider: |base_url, context| super::provider_at(base_url, context),
///     recordings: concat!(env!("CARGO_MANIFEST_DIR"), "/src/example/recordings"),
///     stt: SttCase::new("example-stt-1", clip(), "en"),
///     tts: TtsCase::new("example-tts-1", "ava", "Hello.", AudioFormat::Wav),
///     cap: [stt.sync, stt.language_hint, tts.synthesis, common.error_mapping],
///     unsupported: [tts.speed],
/// }
/// ```
///
/// One call takes one speech-to-text case and one text-to-speech case. A
/// provider that needs more, for example a second clip or a clip in another
/// language, calls the macro several times, each time in a module of its own
/// so that the generated names do not collide:
///
/// ```ignore
/// mod short {
///     speakmux_core::provider_conformance! { /* the short clip */ }
/// }
/// mod hindi {
///     speakmux_core::provider_conformance! { /* a Hindi clip, its own recordings */ }
/// }
/// ```
///
/// `cargo xtask check-manifests` matches a generated test by the provider's
/// module, the first part of its path, and by its own name, the last part.
/// The modules in between do not matter, so `example::tests::cap_stt_sync`
/// and `example::tests::short::cap_stt_sync` are the same evidence.
///
/// The inputs, in this order:
///
/// - `provider`: a closure or function that builds the provider from a base
///   URL (`url::Url`) and a
///   [`ProviderContext`](crate::speech::ProviderContext). Every test calls it
///   with the base URL of a local replay server, which has the path `/v1/`
///   as a real provider's base URL has a path. The server answers 404
///   anywhere else, so the provider must send its requests under that URL.
/// - `recordings`: the folder of the provider's recordings, as anything that
///   is `AsRef<Path>`.
/// - `stt`: an [`SttCase`](crate::testkit::SttCase), the model and clip the
///   speech-to-text checks send, and the request fields that must hold the
///   language and the prompt (`language` and `prompt` unless the case says
///   otherwise). Leave the line out for a provider without speech-to-text.
/// - `tts`: a [`TtsCase`](crate::testkit::TtsCase), the model, voice and text
///   the text-to-speech checks send, the request field that must hold the
///   speed (`speed` unless the case says otherwise) and the sample rate the
///   `tts.format_pcm` tests ask for (24000 Hz unless the case says
///   otherwise). Leave the line out for a provider without text-to-speech.
///   At least one of `stt` and `tts` is needed.
/// - `cap`: the capabilities the provider has, as `section.key`.
/// - `unsupported`: the capabilities the provider refuses, as `section.key`.
///
/// For each entry of `cap` the macro generates `cap_<section>_<key>`. It
/// replays the recording `<section>_<key>` from `recordings` and runs the
/// check of that name in [`checks`](crate::testkit::checks), which states the
/// contract. These entries differ:
///
/// - `tts.voices` replays `tts_voices` when the folder has it and otherwise
///   runs against a server with no recording, for a voice list fixed in code;
/// - `stt.live` and `stt.live_partials` both replay the session
///   `stt_live.frames.jsonl`;
/// - `common.error_mapping` replays `error_auth` and `error_bad_request`;
/// - `common.quota_detection` replays `error_quota`;
/// - `common.outbound_proxy` replays `stt_sync` and the session `stt_live`
///   when `stt` is given and `tts_synthesis` and `tts_stream` when `tts` is, through an HTTP proxy and
///   through a SOCKS5 one. A provider whose two kinds stand in two calls of
///   the macro lists it in both.
///
/// The first two `common` tests make a plain transcription when `stt` is
/// given and a plain synthesis otherwise.
///
/// For each entry of `unsupported` the macro generates
/// `unsupported_<section>_<key>`. It runs the check of that name in
/// [`unsupported`](crate::testkit::unsupported): the call must fail with an
/// `UnsupportedCapability` error before any request is sent. `tts.stream` is
/// the exception: it replays `tts_synthesis`, and the provider must give the
/// speech as a whole answer.
///
/// A capability with no check, or one whose `stt` or `tts` input is missing,
/// is a compile error that names it.
#[macro_export]
macro_rules! provider_conformance {
    (
        provider: $provider:expr,
        recordings: $recordings:expr,
        stt: $stt:expr,
        tts: $tts:expr,
        cap: $cap:tt,
        unsupported: $unsupported:tt $(,)?
    ) => {
        $crate::__conformance_each! {
            { ($provider) ($recordings) [$stt] [$tts] } $cap $unsupported
        }
    };
    (
        provider: $provider:expr,
        recordings: $recordings:expr,
        stt: $stt:expr,
        cap: $cap:tt,
        unsupported: $unsupported:tt $(,)?
    ) => {
        $crate::__conformance_each! {
            { ($provider) ($recordings) [$stt] [] } $cap $unsupported
        }
    };
    (
        provider: $provider:expr,
        recordings: $recordings:expr,
        tts: $tts:expr,
        cap: $cap:tt,
        unsupported: $unsupported:tt $(,)?
    ) => {
        $crate::__conformance_each! {
            { ($provider) ($recordings) [] [$tts] } $cap $unsupported
        }
    };
}

/// Expands the two capability lists into one test each.
#[doc(hidden)]
#[macro_export]
macro_rules! __conformance_each {
    (
        $context:tt
        [$($cap_section:ident . $cap_key:ident),* $(,)?]
        [$($un_section:ident . $un_key:ident),* $(,)?]
    ) => {
        $($crate::__conformance_cap! { $cap_section $cap_key $context })*
        $($crate::__conformance_unsupported! { $un_section $un_key $context })*
    };
}

/// Names the test, the recording and the check of one supported capability.
#[doc(hidden)]
#[macro_export]
macro_rules! __conformance_cap {
    (stt sync $c:tt) => {
        $crate::__conformance_stt! { cap_stt_sync plain "stt_sync" checks::stt_sync $c }
    };
    (stt language_hint $c:tt) => {
        $crate::__conformance_stt! {
            cap_stt_language_hint wire "stt_language_hint" checks::stt_language_hint $c
        }
    };
    (stt language_detect $c:tt) => {
        $crate::__conformance_stt! {
            cap_stt_language_detect plain "stt_language_detect" checks::stt_language_detect $c
        }
    };
    (stt prompt $c:tt) => {
        $crate::__conformance_stt! { cap_stt_prompt wire "stt_prompt" checks::stt_prompt $c }
    };
    (stt verbose $c:tt) => {
        $crate::__conformance_stt! { cap_stt_verbose plain "stt_verbose" checks::stt_verbose $c }
    };
    (stt word_timestamps $c:tt) => {
        $crate::__conformance_stt! {
            cap_stt_word_timestamps plain "stt_word_timestamps" checks::stt_word_timestamps $c
        }
    };
    (stt confidence $c:tt) => {
        $crate::__conformance_stt! {
            cap_stt_confidence plain "stt_confidence" checks::stt_confidence $c
        }
    };
    (stt live $c:tt) => {
        $crate::__conformance_stt! { cap_stt_live session "stt_live" checks::stt_live $c }
    };
    (stt live_partials $c:tt) => {
        $crate::__conformance_stt! {
            cap_stt_live_partials session "stt_live" checks::stt_live_partials $c
        }
    };
    (tts synthesis $c:tt) => {
        $crate::__conformance_tts! {
            cap_tts_synthesis plain "tts_synthesis" checks::tts_synthesis $c
        }
    };
    (tts format_wav $c:tt) => {
        $crate::__conformance_tts! {
            cap_tts_format_wav plain "tts_format_wav" checks::tts_format_wav $c
        }
    };
    (tts format_mp3 $c:tt) => {
        $crate::__conformance_tts! {
            cap_tts_format_mp3 plain "tts_format_mp3" checks::tts_format_mp3 $c
        }
    };
    (tts format_opus $c:tt) => {
        $crate::__conformance_tts! {
            cap_tts_format_opus plain "tts_format_opus" checks::tts_format_opus $c
        }
    };
    (tts format_pcm $c:tt) => {
        $crate::__conformance_tts! {
            cap_tts_format_pcm plain "tts_format_pcm" checks::tts_format_pcm $c
        }
    };
    (tts voices $c:tt) => {
        $crate::__conformance_tts! { cap_tts_voices optional "tts_voices" checks::tts_voices $c }
    };
    (tts stream $c:tt) => {
        $crate::__conformance_tts! { cap_tts_stream plain "tts_stream" checks::tts_stream $c }
    };
    (tts speed $c:tt) => {
        $crate::__conformance_tts! { cap_tts_speed wire "tts_speed" checks::tts_speed $c }
    };
    (common error_mapping $c:tt) => {
        $crate::__conformance_common! {
            cap_common_error_mapping common_error_mapping ["error_auth", "error_bad_request"] $c
        }
    };
    (common quota_detection $c:tt) => {
        $crate::__conformance_common! {
            cap_common_quota_detection common_quota_detection ["error_quota"] $c
        }
    };
    (common outbound_proxy $c:tt) => {
        $crate::__conformance_outbound! { $c }
    };
    ($section:ident $key:ident $c:tt) => {
        compile_error!(concat!(
            "provider_conformance!: there is no conformance check for `",
            stringify!($section),
            ".",
            stringify!($key),
            "`"
        ));
    };
}

/// Names the test and the check of one unsupported capability.
#[doc(hidden)]
#[macro_export]
macro_rules! __conformance_unsupported {
    (stt language_hint $c:tt) => {
        $crate::__conformance_stt! {
            unsupported_stt_language_hint refused "" unsupported::stt_language_hint $c
        }
    };
    (stt prompt $c:tt) => {
        $crate::__conformance_stt! { unsupported_stt_prompt refused "" unsupported::stt_prompt $c }
    };
    (stt verbose $c:tt) => {
        $crate::__conformance_stt! {
            unsupported_stt_verbose refused "" unsupported::stt_verbose $c
        }
    };
    (stt word_timestamps $c:tt) => {
        $crate::__conformance_stt! {
            unsupported_stt_word_timestamps refused "" unsupported::stt_word_timestamps $c
        }
    };
    (stt live $c:tt) => {
        $crate::__conformance_stt! { unsupported_stt_live refused "" unsupported::stt_live $c }
    };
    (stt live_partials $c:tt) => {
        $crate::__conformance_stt! {
            unsupported_stt_live_partials refused "" unsupported::stt_live_partials $c
        }
    };
    (tts format_wav $c:tt) => {
        $crate::__conformance_tts! {
            unsupported_tts_format_wav refused "" unsupported::tts_format_wav $c
        }
    };
    (tts format_mp3 $c:tt) => {
        $crate::__conformance_tts! {
            unsupported_tts_format_mp3 refused "" unsupported::tts_format_mp3 $c
        }
    };
    (tts format_opus $c:tt) => {
        $crate::__conformance_tts! {
            unsupported_tts_format_opus refused "" unsupported::tts_format_opus $c
        }
    };
    (tts format_pcm $c:tt) => {
        $crate::__conformance_tts! {
            unsupported_tts_format_pcm refused "" unsupported::tts_format_pcm $c
        }
    };
    (tts voices $c:tt) => {
        $crate::__conformance_tts! { unsupported_tts_voices refused "" unsupported::tts_voices $c }
    };
    // A provider that cannot stream speaks all the same, so this one needs an
    // answer.
    (tts stream $c:tt) => {
        $crate::__conformance_tts! {
            unsupported_tts_stream plain "tts_synthesis" unsupported::tts_stream $c
        }
    };
    (tts speed $c:tt) => {
        $crate::__conformance_tts! { unsupported_tts_speed refused "" unsupported::tts_speed $c }
    };
    ($section:ident $key:ident $c:tt) => {
        compile_error!(concat!(
            "provider_conformance!: there is no unsupported check for `",
            stringify!($section),
            ".",
            stringify!($key),
            "`"
        ));
    };
}

/// Starts the server one generated test talks to. `plain` and `wire` replay a
/// recording, `optional` replays it when it exists, `session` replays a live
/// session, `refused` has none.
#[doc(hidden)]
#[macro_export]
macro_rules! __conformance_server {
    (refused $recordings:expr, $recording:literal) => {
        $crate::testkit::silent().await
    };
    (optional $recordings:expr, $recording:literal) => {
        $crate::testkit::replay_if_recorded($recordings, $recording).await
    };
    (session $recordings:expr, $recording:literal) => {
        $crate::testkit::replay_session($recordings, $recording).await
    };
    ($kind:ident $recordings:expr, $recording:literal) => {
        $crate::testkit::replay_from($recordings, $recording).await
    };
}

/// Calls one check. `wire` checks also look at the request the server saw,
/// and `refused` checks at whether it saw one.
#[doc(hidden)]
#[macro_export]
macro_rules! __conformance_call {
    (wire $module:ident :: $check:ident, $provider:ident, $case:ident, $server:ident) => {
        $crate::testkit::$module::$check(&$provider, &$case, ::core::option::Option::Some(&$server))
            .await
    };
    (refused $module:ident :: $check:ident, $provider:ident, $case:ident, $server:ident) => {
        $crate::testkit::$module::$check(&$provider, &$case, &$server).await
    };
    ($kind:ident $module:ident :: $check:ident, $provider:ident, $case:ident, $server:ident) => {
        $crate::testkit::$module::$check(&$provider, &$case).await
    };
}

/// Generates one speech-to-text test.
#[doc(hidden)]
#[macro_export]
macro_rules! __conformance_stt {
    (
        $name:ident $kind:ident $recording:literal $module:ident :: $check:ident
        { ($provider:expr) ($recordings:expr) [$stt:expr] $tts:tt }
    ) => {
        #[test]
        fn $name() {
            $crate::testkit::run(async {
                let server = $crate::__conformance_server!($kind $recordings, $recording);
                let provider = server.provider($provider);
                let case: $crate::testkit::SttCase = $stt;
                $crate::__conformance_call!($kind $module::$check, provider, case, server);
            });
        }
    };
    ($name:ident $kind:ident $recording:literal $module:ident :: $check:ident $context:tt) => {
        compile_error!(concat!(
            "provider_conformance!: `",
            stringify!($name),
            "` needs the `stt:` input"
        ));
    };
}

/// Generates one text-to-speech test.
#[doc(hidden)]
#[macro_export]
macro_rules! __conformance_tts {
    (
        $name:ident $kind:ident $recording:literal $module:ident :: $check:ident
        { ($provider:expr) ($recordings:expr) $stt:tt [$tts:expr] }
    ) => {
        #[test]
        fn $name() {
            $crate::testkit::run(async {
                let server = $crate::__conformance_server!($kind $recordings, $recording);
                let provider = server.provider($provider);
                let case: $crate::testkit::TtsCase = $tts;
                $crate::__conformance_call!($kind $module::$check, provider, case, server);
            });
        }
    };
    ($name:ident $kind:ident $recording:literal $module:ident :: $check:ident $context:tt) => {
        compile_error!(concat!(
            "provider_conformance!: `",
            stringify!($name),
            "` needs the `tts:` input"
        ));
    };
}

/// Generates one test of the error recordings. It transcribes when there is a
/// speech-to-text case and synthesizes otherwise.
#[doc(hidden)]
#[macro_export]
macro_rules! __conformance_common {
    (
        $name:ident $check:ident [$($recording:literal),+]
        { ($provider:expr) ($recordings:expr) [$stt:expr] $tts:tt }
    ) => {
        #[test]
        fn $name() {
            $crate::testkit::run(async {
                let case: $crate::testkit::SttCase = $stt;
                $crate::testkit::checks::$check($(
                    &$crate::testkit::replayed_transcribe($recordings, $recording, $provider, &case)
                        .await
                ),+);
            });
        }
    };
    (
        $name:ident $check:ident [$($recording:literal),+]
        { ($provider:expr) ($recordings:expr) [] [$tts:expr] }
    ) => {
        #[test]
        fn $name() {
            $crate::testkit::run(async {
                let case: $crate::testkit::TtsCase = $tts;
                $crate::testkit::checks::$check($(
                    &$crate::testkit::replayed_synthesize($recordings, $recording, $provider, &case)
                        .await
                ),+);
            });
        }
    };
}

/// Generates the test that every call goes through the proxy: a transcription
/// when there is a speech-to-text case, a synthesis when there is a
/// text-to-speech case, both when there are both.
#[doc(hidden)]
#[macro_export]
macro_rules! __conformance_outbound {
    ({ ($provider:expr) ($recordings:expr) [$($stt:expr)?] [$($tts:expr)?] }) => {
        #[test]
        fn cap_common_outbound_proxy() {
            $crate::testkit::run(async {
                $($crate::testkit::transcribes_through_proxies($recordings, $provider, &$stt)
                    .await;)?
                $($crate::testkit::speaks_through_proxies($recordings, $provider, &$tts).await;)?
            });
        }
    };
}
