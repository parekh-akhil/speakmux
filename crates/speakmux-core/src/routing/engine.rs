//! The chain engine: one request through the steps and targets of a
//! [`Chain`].
//!
//! The engine composes the six parts. It asks them and does what they say:
//!
//! - the voices rule says which voice a target is asked for, when the request
//!   names a voice alias;
//! - the limits of a target say whether the request may be sent to it at
//!   all;
//! - the selectors give the order of the targets of a step, and hear of
//!   every outcome of a call;
//! - the health tracker says which target to skip and which is worth a try
//!   when all are skipped, and hears of every outcome with the time its
//!   call began;
//! - the retry policy says whether the target that failed is called again,
//!   and after what wait;
//! - the fallback rule says whether the chain moves on or stops.
//!
//! What the engine adds is time: each call is bounded by the deadline of its
//! step and of the chain, and no call starts once either has passed. Beyond
//! that it does two things of its own. It turns a call that a deadline cut
//! into a failure of kind `Timeout` for the retry policy, the fallback rule
//! and the trace. And when every target is cooling down it makes one try
//! after all, on the target whose cooldown ends soonest among those the
//! health tracker names as worth a try. A part that is switched off answers
//! as if it were not there, so the engine has no case for it.
//!
//! # One request
//!
//! For each step in order, the written targets of the step are ordered (see
//! [`Chain`]) and tried one after the other. Each written target is first
//! checked against its limits, languages and voices
//! ([`limits`](super::limits)), with the gateway's `[chunking]` and
//! `[language]` settings. Limits, languages and voices belong to the model,
//! not to a key, so this is done once per written target. A request over
//! one is refused for the written target without a call: the refusal is in
//! the trace as one attempt that took no time, under the written target
//! with its first credential (`provider/model`), and goes to the fallback
//! rule as in point 5 below. The keys of a refused written target are not
//! ordered, so a round robin among them does not move. Health and the
//! selectors do not hear of a refusal, because the target did nothing, and
//! the retry policy is not asked, because the same request would be refused
//! again.
//!
//! The voice of a text-to-speech request is found for the written target
//! just before that check, by one rule, [`voices`](super::voices). When the
//! request names an alias it is the voice the alias has for the target, for
//! the language of the request; a name that is no alias, and every name while
//! `[voices]` is off, is the voice as written. The voice found, and not the
//! name of the alias, is checked against the voices the target lists and is
//! sent to it: with every credential, every retry and every piece of a text,
//! and in the one try when every target is cooling down. The next written
//! target gets a voice of its own. A target the alias has no voice for is
//! refused as one that does not offer the voice is, also when it lists no
//! voices. So the name of an alias never reaches a provider.
//!
//! The credentials of a written target that was not refused are ordered
//! when the request gets to that written target, and not before: a round
//! robin among the keys of a provider moves only for a request that reaches
//! the provider. For each target:
//!
//! 1. A target that is cooling down is skipped. That is no call, takes no
//!    time and leaves nothing in the trace.
//! 2. The target is called. The call is cut when the step's time is over.
//!    A call that was cut is in the trace as a failure of kind `Timeout`,
//!    and goes to the retry policy and the fallback rule as one. Health and
//!    the selectors are told that it was cut, the time it was given and the
//!    whole time of its step: what a cut says about a target is theirs to
//!    judge. Whether a failure is the provider's fault is not the engine's
//!    to judge either: the error says so itself
//!    ([`ProviderError::is_providers_fault`](crate::speech::ProviderError::is_providers_fault)).
//! 3. On an answer, the request is done.
//! 4. On a failure the retry policy is asked. If it gives a wait, the engine
//!    waits and calls the same target again, whether or not the failure
//!    started a cooldown for it. A wait that is over only when the step's
//!    time is (a timer may end a little late) is followed by no call: the
//!    failure stands as if no wait had been given.
//! 5. Otherwise the fallback rule is asked. `Stop` ends the request with
//!    [`ChainError::Stopped`]; `MoveOn` goes to the next target, and after
//!    the last target of a step to the next step.
//!
//! # Text in pieces
//!
//! Text longer than a target's `max_chars` passes the check of its limits
//! only while `[chunking]` is on, the speech format can be joined and the
//! text needs no more than `max_pieces` pieces at that limit; one rule,
//! [`spoken`](super::limits::spoken), decides it for the check and for the
//! engine. Such text is split for that target at its own limit
//! ([`split`](crate::speech::split)) and each piece is sent to it in order,
//! with the voice found for the target and the rest of the request unchanged;
//! the answers are joined ([`join`](crate::speech::join)). For points 2 to 4
//! each piece is a call of its own: it has its own count of `max_attempts`, the trace
//! has an attempt for each call, and a piece that fails is told to health
//! and the selectors as a failed call is. An answer is told to them once,
//! for the whole text, when every piece has answered: to health as an
//! answer to a call that began when the call that answered the last piece
//! did, so that a cooldown that began while the target spoke its earlier
//! pieces is ended by that answer (decision record 0005, point 5), and to
//! the selectors
//! with the time of the pieces added up, so that a target that speaks the
//! text in pieces compares fairly with one that speaks it in one call. When
//! the target gives up on a piece, the target has failed.
//! When the pieces cannot be joined, that is an answer of the target that
//! cannot be used: one more attempt in the trace, of kind `InvalidResponse`
//! with no time of its own, of which health and the selectors hear as of a
//! failed call. Either way the fallback rule of point 5 decides; the next
//! target is sent the whole text again, split at its own limit if it has
//! one.
//!
//! The pieces share the time of the step. A piece cut by the deadline counts
//! for health and the selectors as a cut of the whole text, with the time
//! the target had when its first piece started, not what its own earlier
//! pieces left over: a target too
//! slow for the whole text is set aside as one too slow for a single call
//! is. No piece starts once the step's time is over; the target then fails
//! as if cut: one more attempt in the trace, of kind `Timeout` with no time
//! of its own, and a cut told to health and the selectors in the same way.
//! Text that is empty or only whitespace is refused by the check of the
//! limits as an invalid request, so no call is made and the chain stops.
//!
//! A step's time starts when the step starts, and is the step's deadline or
//! what is left of the chain's, whichever is shorter. That is the whole time
//! of the step: the first call of a step has all of it, and a later call
//! has what the calls and waits before it left over. When it is over the
//! chain goes to the next step. When the chain's deadline has passed the
//! request ends with [`ChainError::Deadline`]; when the targets are used up
//! before that, as the next section says.
//!
//! # Speech that is sent on while it is made
//!
//! A request for streamed speech goes through the same loop, and a call
//! ends at the first sound. What the loop does then differs in two ways:
//! text in pieces is opened with its first piece alone, and health is told
//! nothing of an answer yet. The rest is
//! [`StreamedSpeech`](super::stream::StreamedSpeech)'s.
//!
//! # When the targets are used up
//!
//! When every call that failed failed with the same code, the request ends
//! with [`ChainError::AllFailed`] and that code: every target was out of
//! quota, say, and the caller is told so (`provider_quota`), or every key
//! was rejected (`provider_auth`). A call cut by a deadline
//! counts as `provider_timeout`, and a target that failed between its
//! pieces or whose pieces could not be joined counts as a failed call too.
//! A refusal by the limits is no call: refusals beside failed calls that
//! share a code leave the code standing. Any other mix ends the request
//! with [`ChainError::Exhausted`]: the targets ran out. So does an
//! `invalid_request` shared by every call: a provider's `invalid_request`
//! lets the chain move on only when the target does not know its model,
//! which is no fault of the request.
//!
//! # When only refusals ended the request
//!
//! When no call was made, no target was skipped and every attempt is a
//! refusal by the limits, no retry can help: a clip over every target's
//! `max_bytes` is as large the next time. The request then ends with
//! [`ChainError::Refused`], whose code is the refusal's (`input_too_large`,
//! `unsupported_format` and so on), not `chain_exhausted`. When the refusals
//! differ in kind, the first refusal of the request gives the code. A
//! request in which no call was made took no time, so this comes before the
//! deadline.
//!
//! # When every target is cooling down
//!
//! If no call was made because every target of every step was skipped or
//! refused by its limits, the chain does not fail at once. A refusal is not
//! a call. The chain calls one target after all: the one whose cooldown
//! ends soonest among those skipped that the health tracker holds to be
//! worth a try, within the time of that target's step, with the usual
//! retries and the usual end. A skipped target has passed the check of its
//! limits already. If that call answers, the health tracker ends the
//! target's cooldown. If no target is worth a try, because the key of every
//! skipped target was rejected, the request ends with
//! [`ChainError::AllFailed`] and `provider_auth`, as the request whose calls
//! found the keys rejected did. As there, a refusal of another target leaves
//! the code standing.

mod run;

pub(super) use self::run::Run;
use super::call::{Synthesize, Transcribe};
use super::chain::{Chain, Steps};
use super::stream::{Open, Opened};
use super::time::Jitter;
use super::trace::{ChainError, Routed};
use crate::config::ChainKind;
use crate::speech::{Speech, SttRequest, Transcript, TtsRequest};

impl Chain {
    /// Transcribes one clip with the first target of the chain that
    /// answers. The `model` of `request` is replaced by the model of each
    /// target that is called. `jitter` gives the random part of retry waits
    /// and of the `latency` strategy.
    ///
    /// The time is read from the tokio clock, and waits are tokio sleeps, so
    /// the call must run inside a tokio runtime with time enabled.
    ///
    /// # Errors
    ///
    /// Returns [`ChainError::Stopped`] when a target failed and the fallback
    /// rule did not allow another to be tried, [`ChainError::Refused`] when
    /// no call was made and every target reached was refused by its limits,
    /// [`ChainError::AllFailed`] when every target that could be tried
    /// failed and the failed calls shared one code, or when only targets
    /// whose key is set aside as rejected are left,
    /// [`ChainError::Exhausted`] when they failed otherwise,
    /// [`ChainError::Deadline`] when the chain's deadline passed first, and
    /// [`ChainError::WrongKind`] when the chain is a text-to-speech chain.
    pub async fn transcribe(
        &self,
        request: SttRequest,
        jitter: &dyn Jitter,
    ) -> Result<Routed<Transcript>, ChainError> {
        let Steps::Stt(steps) = &self.steps else {
            return Err(self.wrong_kind(ChainKind::Stt));
        };
        Run::new(self, jitter, &Transcribe(request))
            .through(steps)
            .await
    }

    /// Synthesizes speech with the first target of the chain that answers.
    /// The `model` of `request` is replaced by the model of each target
    /// that is called. `jitter` gives the random part of retry waits and of
    /// the `latency` strategy.
    ///
    /// The time is read from the tokio clock, and waits are tokio sleeps, so
    /// the call must run inside a tokio runtime with time enabled.
    ///
    /// # Errors
    ///
    /// Returns [`ChainError::Stopped`] when a target failed and the fallback
    /// rule did not allow another to be tried, [`ChainError::Refused`] when
    /// no call was made and every target reached was refused by its limits,
    /// [`ChainError::AllFailed`] when every target that could be tried
    /// failed and the failed calls shared one code, or when only targets
    /// whose key is set aside as rejected are left,
    /// [`ChainError::Exhausted`] when they failed otherwise,
    /// [`ChainError::Deadline`] when the chain's deadline passed first, and
    /// [`ChainError::WrongKind`] when the chain is a speech-to-text chain.
    pub async fn synthesize(
        &self,
        request: TtsRequest,
        jitter: &dyn Jitter,
    ) -> Result<Routed<Speech>, ChainError> {
        let Steps::Tts(steps) = &self.steps else {
            return Err(self.wrong_kind(ChainKind::Tts));
        };
        Run::new(self, jitter, &Synthesize(request))
            .through(steps)
            .await
    }

    /// Opens speech with the first target of the chain that gives a sound
    /// ([`stream`](super::stream)).
    pub(super) async fn open(
        &self,
        request: TtsRequest,
        jitter: &dyn Jitter,
    ) -> Result<Routed<Opened>, ChainError> {
        let Steps::Tts(steps) = &self.steps else {
            return Err(self.wrong_kind(ChainKind::Tts));
        };
        Run::new(self, jitter, &Open(Synthesize(request)))
            .through(steps)
            .await
    }

    pub(super) fn wrong_kind(&self, asked: ChainKind) -> ChainError {
        ChainError::WrongKind {
            chain: self.kind(),
            asked,
        }
    }
}
