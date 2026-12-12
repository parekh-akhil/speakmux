# Routing

This page says what happens to one request that is sent through a chain: which provider is
called, when a call is made again, when another provider is tried, and when a provider is left
out for a while.

The rules and the reasons for them are in
[decision record 0005](adr/0005-routing-retries-and-health.md). Every field named here is listed
in [configuration.md](configuration.md).

## What exists today

The chain engine is built and tested. There is no gateway server yet, so today the engine is
reached only from tests, and `speakmux check-config` only checks a configuration file. Nothing on
this page can be tried against a running gateway yet. See [Limits](#limits).

## Words

- A **chain** is an ordered list of steps. It serves speech to text or text to speech.
- A **step** holds one or more targets that can do the same job, and a strategy for their order.
- A step writes a target as `provider/model`. A provider entry with several credentials gives one
  **target** per credential.
- A **key** is one provider entry with one of its credentials, whatever the model.
- An **attempt** is one call to one target.

### The `#2` in a target's name

A target is shown as `provider/model` when it uses the first credential of its provider entry. For
a later credential the place of the credential in the entry's `credentials` list is added after a
`#`. With

```toml
[providers.groq]
credentials = ["env:GROQ_KEY_1", "env:GROQ_KEY_2"]
```

`groq/whisper-large-v3-turbo` is that model called with the key in `GROQ_KEY_1`, and
`groq/whisper-large-v3-turbo#2` is the same model called with the key in `GROQ_KEY_2`. The list of
attempts and the message of an error use this form. A key itself is never shown.

## One request, step by step

1. The request is given to a chain. A speech-to-text request to a text-to-speech chain, or the
   other way round, is refused at once with the code `chain_kind_mismatch`. No call is made.
2. The chain's deadline (`deadline_ms`) starts.
3. The steps run in order. A step starts only if the chain's deadline has not passed. Its time is
   its own `deadline_ms`, or what is left of the chain's when that is less. A step without a
   `deadline_ms` has what is left of the chain's.
4. The step's `strategy` puts its written targets in an order.
5. The chain takes the first written target. The `strategy` of its provider entry puts that
   entry's keys in an order. This is done only now, when the request has reached this provider.
6. For each target in that order:
   1. If the step's time is over, the chain goes to the next step.
   2. If the target is cooling down, it is skipped. That is no call. It takes no time and is not
      in the list of attempts.
   3. Otherwise the target is called, with the model of the target in place of the model of the
      request. The call is cut when the step's time is over, and a call that was cut is a failure
      of the kind "timeout".
7. An answer ends the request. The caller gets the answer, the target that gave it and the list of
   every attempt.
8. After a failure, health and the `latency` strategy are told about it. Then the retry rule is
   asked. If it gives a wait, the chain waits and calls the same target again.
9. Otherwise the fallback rule is asked. It either stops the chain, and the failure is returned,
   or lets the chain move on: to the next key of the same provider, then to the next written
   target of the step, then to the next step.
10. When the last step is done without an answer, the request ends with an error (see
    [How a request without an answer ends](#how-a-request-without-an-answer-ends)). There is one
    exception: if no call was made because every target is cooling down, one of them is called
    after all (see [Every target is cooling down](#every-target-is-cooling-down)).

A request is never sent to two targets at the same time.

## Worked examples

The examples use this file. `backup` stands for any server that uses the OpenAI audio format.

```toml
[providers.groq]
credentials = ["env:GROQ_KEY_1", "env:GROQ_KEY_2"]

[providers.backup]
kind = "openai_compatible"
base_url = "https://speech.example.com/v1"
credentials = ["env:BACKUP_KEY"]

[chains.listen]
kind = "stt"
deadline_ms = 20000

[[chains.listen.steps]]
targets = ["groq/whisper-large-v3-turbo", "backup/whisper-1"]
deadline_ms = 8000
```

Every switch has its default. The one step has three targets, tried in this order:
`groq/whisper-large-v3-turbo`, `groq/whisper-large-v3-turbo#2`, `backup/whisper-1`.

### Retry with backoff

The first target answers with status 503 after 300 ms. That failure may not happen twice, so it is
worth one more call.

1. `max_attempts` is 2, and one call was made, so one retry is allowed.
2. The wait before the first retry is a random time between 0 and `base_delay_ms` (250 ms). Say it
   is 180 ms.
3. At 480 ms the same target is called again. It answers. The list of attempts has two entries
   for `groq/whisper-large-v3-turbo`: a failure with the code `provider_error`, and a success.

If the second call fails too, the target has had its two calls and the chain moves on to
`groq/whisper-large-v3-turbo#2`.

With a higher `max_attempts`, the longest wait doubles each time: up to 250 ms, then 500 ms, then
1000 ms, and never more than `max_delay_ms` (5000 ms). The wait is random between zero and that
length, so that many clients do not retry at the same moment.

Other things to know:

- Only a timeout, a connection failure, a status of 500 or above and, in the case below, a quota
  error are retried. A rejected key or a clip that is too large is not sent again.
- A provider may say how long to wait (the `retry-after` header). With a 503 and `retry-after: 2`,
  the wait is exactly 2 seconds. A wait the provider asks for above `max_delay_ms` is not waited
  for: the chain moves on.
- A quota error (status 429) is retried only when the provider said how long to wait.
- A retry is made only if its wait ends before the step's time is over.
- The count is per target and per step. A target written in two steps can be called
  `max_attempts` times in each.

### Fallback

The first target answers with status 401: the provider rejects the key in `GROQ_KEY_1`.

1. A rejected key is not retried.
2. The fallback rule lets the chain move on, because `on_auth` is on.
3. `groq/whisper-large-v3-turbo#2` is called and answers. The list of attempts has
   `groq/whisper-large-v3-turbo` with the code `provider_auth`, then
   `groq/whisper-large-v3-turbo#2` with a success.

Had the second key failed as well, `backup/whisper-1` would have been called.

With `on_auth = false` the request ends after the first attempt, and the caller gets the
provider's error with the code `provider_auth`.

A request that the provider calls invalid, with status 400 or 422, always ends the request. The
request itself is wrong, and another provider would refuse it too.

Status 404 is different, and the chain moves on after it. Each target is sent its own model, so a
404 says that this target does not know the model or the path: the model was retired or mistyped,
or the `base_url` has the wrong path. Another target may well answer. With `groq/a-retired-model`
written before `backup/whisper-1`, the list of attempts has `groq/a-retired-model` with the code
`invalid_request`, then the same for the second key of `groq`, then `backup/whisper-1` with a
success. A 404 is not retried and sets nothing aside. Its switch is `on_unsupported`: with
`on_unsupported = false` it ends the request like any other invalid request.

### Round robin over several keys

Add `strategy = "round_robin"` to `[providers.groq]`. The keys of `groq` are then tried starting
one place further on each request:

| Request | Order |
| --- | --- |
| 1 | `groq/whisper-large-v3-turbo`, `groq/whisper-large-v3-turbo#2`, `backup/whisper-1` |
| 2 | `groq/whisper-large-v3-turbo#2`, `groq/whisper-large-v3-turbo`, `backup/whisper-1` |
| 3 | As request 1 |

When every call answers, each key gets half of the requests. The second key in a row is called
only when the first one fails.

`strategy = "round_robin"` on the step does the same among the written targets: one request
starts with `groq`, the next with `backup`. With `round_robin` on both, the first calls are spread
evenly over every pair of written target and key.

The keys of a provider are put in order only when a request reaches that provider. A request that
is answered by an earlier target does not move the provider's round robin.

### Latency selection

Add `strategy = "latency"` to the step. The step then tries the faster of `groq` and `backup`
first.

1. Request 1: neither was called yet, so the written order is used. `groq` answers in 400 ms.
2. Request 2: `backup` was never called, so it goes first, to get measured. It answers in 900 ms.
3. From request 3 on, `groq` is first: 400 ms against 900 ms.
4. Each answer moves the average of its target: the new average is 0.2 times the new time plus
   0.8 times the old average (`weight` is 0.2). If `groq` once takes 1500 ms, its average becomes
   0.2 × 1500 + 0.8 × 400 = 620 ms. It is still first.
5. One request in ten (`explore_one_in`), chosen at random, puts `backup` first. That is how a
   provider that became faster is noticed.

What a failure does:

- A timeout, a connection failure or a status of 500 or above counts as a call that took the
  whole time of the step. If a call to `groq` hangs until the 8000 ms of this step are over, the
  average of `groq` becomes 0.2 × 8000 + 0.8 × 400 = 1920 ms, and `backup` goes first. `groq` is
  then called when `backup` fails and on one request in ten, and five answers of 400 ms bring its
  average back under 900 ms.
- A failure never lowers an average. A target cannot look faster for having failed.
- Any other failure (a rejected key, a quota error, a refused request) leaves the average alone.
- A target that was called and has never answered is tried after every target that has an
  average.

The time of `groq` in this step is the average over the calls of both its keys. To order the keys
themselves by their time, put `strategy = "latency"` on `[providers.groq]`.

### A cooldown after a quota error

The first target answers with status 429 and does not say how long to wait.

1. A quota error without a wait from the provider is not retried.
2. The chain moves on to `groq/whisper-large-v3-turbo#2`, which answers.
3. The key in `GROQ_KEY_1` is set aside for `quota_cooldown_ms` (60 seconds). The cooldown belongs
   to the key: every model of `groq` with that key is set aside.
4. Requests in the next 60 seconds skip it. They start with `groq/whisper-large-v3-turbo#2`, and
   the skipped target is not in their list of attempts.
5. After 60 seconds the key is used again. No call is needed to bring it back.

If the provider says how long to wait, that time is the cooldown, up to `max_cooldown_ms`
(5 minutes). With `retry-after: 30`, the 30 seconds are more than `max_delay_ms`, so the request
does not wait: it moves on, and the key is set aside for 30 seconds. With `retry-after: 2`, the
request waits 2 seconds and calls the same key again.

A target that fails `failure_threshold` (3) times in a row with a timeout, a connection failure or
a status of 500 or above is set aside too, for `failure_cooldown_ms` (30 seconds). Unlike a quota
cooldown, this one belongs to the target: one key with one model. If the first call after the
cooldown fails again, the next cooldown starts at once and is twice as long: 60, 120, 240 and
then 300 seconds, where `max_cooldown_ms` stops it. A success of a call that began after the
cooldown did ends it and starts the count from nothing. An answer to a call that was already under
way when the cooldown started does not end it.

The cooldown of a key and the cooldown of a target are kept apart, and each is judged on its own.
A success ends the ones that began before its call did. A failure is counted toward the three
whatever the key's cooldown is doing: only the target's own cooldown leaves a failure out, while
it runs and for calls that began no later than it did.

A call that was cut because the step's time was over counts as one of the three failures only
when it had the whole time of the step. A call that got only what an earlier call left over was
cut for want of time, and that says nothing about its target.

### A rejected key

The first target answers with status 401.

1. The request moves on, as in [Fallback](#fallback).
2. The key in `GROQ_KEY_1` is set aside for `auth_cooldown_ms` (10 minutes), for every model.
3. For 10 minutes no request calls a target with that key. A rejected key would be rejected
   again, and each try would cost the request time.
4. After 10 minutes the key is tried again. If the provider still rejects it, it is set aside for
   another 10 minutes.

The state of a target can be read from a chain: available, or cooling down until a time, with the
cause (quota, rejected key, or failures in a row). A dashboard that shows it is not built yet.

### Every target is cooling down

Say the key in `GROQ_KEY_1` hit its quota and is set aside for 60 seconds, the key in `GROQ_KEY_2`
was rejected, and `backup/whisper-1` failed three times in a row and is set aside for 30 seconds.
A request comes in 10 seconds later.

1. All three targets are skipped. No call was made.
2. The chain does not give up at once. It picks the target whose cooldown ends soonest, and never
   one whose key was rejected. Here that is `backup/whisper-1`.
3. That target is called, with the time of its step and the usual retries.
4. If it answers, the request is answered, and the target's cooldown ends: later requests use it
   again.
5. If it fails, no second target is tried. The request ends with an error, `chain_exhausted`
   unless the fallback rule stopped the chain on the provider's own error.

While every target is cooling down, each request makes that one try.

If only rejected keys are left, no call is made at all, and the request ends with
`chain_exhausted` and an empty list of attempts.

## What each switch changes when it is off

| Switch | When it is off |
| --- | --- |
| `[retry] enabled` | A target that failed is not called again in that step for the same request. Nothing waits |
| `[retry] honor_retry_after` | A wait the provider asks for is ignored. The computed wait is used, and a quota error is not retried |
| `[fallback] enabled` | No other target is tried. The failure of the first target that was called is returned, after its retries when `[retry]` is on |
| `[fallback] on_auth`, `on_quota`, `on_too_large`, `on_unsupported`, `on_provider_error` | An error of that group ends the request, and the provider's error is returned. A status of 404 is in the group of `on_unsupported` |
| `[health] enabled` | No target is ever skipped and nothing is remembered. Every request tries the targets in the order of the strategy |
| `strategy` left out | It is `ordered`: targets are tried as written, nothing is spread and nothing is measured |

A part that is off does nothing at all: it does not wait, keep anything or skip a call. With
`[retry]`, `[fallback]` and `[health]` off and every strategy `ordered`, a chain calls its first
target once and returns what it gets.

`[fallback]` is about other targets, and `[retry]` about the same one. They can be switched
separately.

## How a request without an answer ends

| What happened | Code |
| --- | --- |
| A target failed and the fallback rule did not let the chain move on | The code of the provider's error, such as `provider_auth` or `invalid_request` |
| Every target that could be tried failed, or none could be tried | `chain_exhausted` |
| The chain's deadline passed | `provider_timeout` |
| The request is not of the chain's kind | `chain_kind_mismatch` |

The `chain_exhausted` message lists each attempt as a target and a code, for example
`groq/whisper-large-v3-turbo: provider_quota, groq/whisper-large-v3-turbo#2: provider_error`. It
holds no key, no address and no text from a provider.

## Limits

- **No server yet.** The engine is reached only from tests, and `speakmux check-config` validates
  files. The response headers that will name the provider and count the attempts come with the
  server.
- **Health is kept per chain.** Two chains that use the same key do not share what they learned.
  A key that one chain has set aside is still tried by the other until it fails there too.
- **Health and latency are kept in memory.** A restart forgets them, and two gateway processes do
  not share them.
- **Latency is not corrected for the length of the clip or the text.** A provider that happened
  to get the long clips looks slower. Over many requests this evens out; the first few
  measurements can mislead.
- **A target that hangs is set aside only for calls that had the whole time of their step.** A
  call that was cut counts as a failure only when no call or wait of the step came before it. Say
  the first target of a step answers every request with status 404, because its model was
  retired, and the second target hangs. The second is cut on every request, but it never had the
  whole time of the step, so it is never set aside. The cost has a bound: each request spends at
  most the step's `deadline_ms` there before it goes to the next step.
- **Each failed call counts on its own.** A call and its failed retry are two failures for health
  and two times for the `latency` strategy. In the latency example above, one call to `groq` that
  fails with status 503 moves its average from 400 ms to 0.2 × 8000 + 0.8 × 400 = 1920 ms. When
  the retry fails too, the average becomes 0.2 × 8000 + 0.8 × 1920 = 3136 ms, and it then takes
  eight answers of 400 ms, not five, to bring it back under 900 ms. The two are also two of the
  three failures in a row that set the target aside.
- **The defaults are not tuned against real traffic.** They are starting values.
- **A target that failed and never answered** waits behind the measured ones under the `latency`
  strategy. It is called again when they fail or are skipped, or on an exploring request.
- **Long text is not split yet.** A retry sends the whole request again.
- **A provider without a key cannot be configured yet**, so a local engine cannot be a target.
