# Pass-through

speakmux gives every provider the same endpoints. A provider may have more: an option that only it knows, or
an answer in a shape of its own. Pass-through is for those. An app sends the provider's own request to the
gateway with its gateway key, and the gateway sends it on with your key for the provider. The app never
has the provider's key, and what comes back is the provider's own answer.

[api.md](api.md#passthroughprovider) has every rule of the endpoint. The reasons for them are in
[decision record 0017](adr/0017-proxies-and-pass-through.md).

## Turn it on

It is off until you turn it on twice: for the provider, and for the app.

On the web page, open **Services**, choose **Pass-through** on the service, and pick **Speech**. Then open
**Access keys** and switch on **May use pass-through** for the app's key. With the commands:

```sh
speakmux provider passthrough deepgram speech
speakmux key passthrough my-app on
```

A gateway that runs uses both at once. In the settings file, the first is a line of the provider entry:

```toml
[providers.deepgram]
credentials = ["secret:DEEPGRAM_KEY"]
passthrough = "speech"
```

A key written in `[server.auth]` needs no switch: it may use pass-through wherever a provider has it on.

## Call it

The address is `/passthrough/`, the name of the provider entry, and then the path as the provider's own
documentation has it:

```sh
curl "http://127.0.0.1:8080/passthrough/deepgram/v1/listen?model=nova-3&smart_format=true" \
  -H "Authorization: Bearer $SPEAKMUX_GATEWAY_KEY" \
  -H "Content-Type: audio/wav" \
  --data-binary @testdata/audio/en-weather.wav
```

A provider's own library can call it too when it lets you set its address: give it
`http://127.0.0.1:8080/passthrough/<provider>` in place of the provider's, with the rest of the address as
the library has it, and the gateway key as its key. The gateway takes the key where each provider's
library puts it. No library has been tried with it yet.

## What an app reaches

- **Speech** (`"speech"`) reaches the provider's speech endpoints and its list of models, and nothing else.
  [The table](api.md#passthroughprovider) names them. Gemini makes text at the same addresses as speech, so
  there an app can also chat with a model on your account.
- **Everything** (`"all"`) reaches every address of the provider with your key. A provider's key often opens
  the whole account, so an app may then read, change or delete what is in it, or make new keys. Use it only
  for an app that you would give the key itself.

`speakmux check-config` shows what each provider has on and warns of both.

## What it costs

You pay for these calls as for any other, on the provider's bill, and speakmux sets no limit to them. It
does not know what they cost, because it does not read the provider's answers. **Usage** counts them apart,
by service and app, and `speakmux usage` says how many there were. To stop an app, switch its key off, or
pass-through for the provider.

## What it does not do

- No chain, no other provider when one fails, and no second try.
- No WebSocket. For live transcription, use [`/v1/realtime`](api.md#get-v1realtime).
- No calls from a page of another site: the gateway sends no CORS headers.

## When a call fails

| What you see | What to do |
| --- | --- |
| 403 `passthrough_not_allowed` | The app's key has no leave. Switch on **May use pass-through** for it |
| 404 `not_found` | The message says which: no provider of that name has pass-through on, or `"speech"` does not reach that method and path, or the path is not plain (`..`, an empty part, an encoded slash) |
| 400 `invalid_request` | The address carries a key, such as `?key=`. Send the gateway key in a header |
| 502 `provider_error` | There was no answer, or it was a redirect. The line of the call in the gateway's log has the `failure` |
| Any other error in the provider's own shape | The provider said it. Look in its documentation |
