# The web page

speakmux serves a web page at its own address, so opening `http://127.0.0.1:8080` in a browser
shows it. It is a place to try the gateway by hand, see what it did and what it cost, and change its
settings without editing a file. Apps never need it: they keep using the API in [api.md](api.md).

The pictures here are the ones the visual tests take, so they show the page as it is built. Each
page has a phone layout too, and a dark theme; the pictures of both are in
[`web/e2e/__screenshots__/visual.spec.ts`](../web/e2e/__screenshots__/visual.spec.ts).

## Turn it on

The page is built into the program and runs whenever the gateway does. The first time, `speakmux setup` and
`speakmux serve` print a setup link, and `speakmux web` gives a new one. Open it on the same
computer and choose an admin password. Later `speakmux web` opens the page
([docs/commands.md](commands.md)). After that the page asks for that password, and a password manager may fill it in. If you
forget it, `speakmux admin reset-password` sets a new one and signs out every
browser.

The admin pages answer only browsers on the same computer that open the gateway as `localhost` or
`127.0.0.1`, not through a proxy, unless `[admin] allow_remote` is on (see
[configuration.md](configuration.md#admin)); then the gateway must stand behind a proxy with HTTPS.
Before you put any proxy in front of the gateway, read
[Before you expose the gateway to a network](configuration.md#before-you-expose-the-gateway-to-a-network).

![The sign-in page](../web/e2e/__screenshots__/visual.spec.ts/sign-in-desktop-light.png)

## Home

Home says whether the gateway is running and what is left to set up: a service with a key, a route,
and an access key for an app. **Connect an app** shows the few lines that call the gateway from
Python, JavaScript or the command line, with the gateway's own address filled in.

![Home](../web/e2e/__screenshots__/visual.spec.ts/home-desktop-light.png)

## Speak and Listen

**Speak** turns text into speech. Type something or pick a sample, choose a route and a voice, and
hear it. The voice names of the settings file come first, then each service's own voices with their
languages. Only the file types the chosen routes make are offered. The answer plays on the page and
can be downloaded; the page says which service answered, how long it took and which language the text
was spoken in. Each result can be rated from 1 to 5 stars, and the voice list shows each voice's
average rating for the route or model it was rated on. Ratings are kept in this browser only, with
the route, the voice, the service that answered and the day, never the text or the audio; they are
not sent to the gateway.

**Play as it arrives**, under **More options**, plays the speech from its first sound instead of
waiting for all of it, for one service at a time and as WAV. **Stop the sound** silences it, and the
rest of the answer still comes. Once it has been heard, the result says how long the first sound and the whole
answer took, and it can be played again and downloaded like any other. When `[streaming]` is off in
the settings file, the page asks for the whole answer instead.

**Listen** turns speech into text. Record with the microphone, add a recording or use a sample clip,
and the words come back, with when each word was said if you ask for it and the service gives it. If
the browser did not allow the microphone, the page says how to allow it.

**Talk** holds a spoken conversation with a voice agent of the settings file
([configuration.md](configuration.md#voice-agents-agentsname) says how to add one). Press the button and speak; the agent answers
aloud, and the page shows what both said and how soon the last answer began. Speak over the agent to stop it. With
headphones it does not hear itself.

Requests from these three pages count in Activity and Usage as **This page**.

![Speak](../web/e2e/__screenshots__/visual.spec.ts/speak-desktop-light.png)

![Listen](../web/e2e/__screenshots__/visual.spec.ts/listen-desktop-light.png)

![Talk](../web/e2e/__screenshots__/visual.spec.ts/talk-desktop-light.png)

## Activity and Usage

**Activity** lists each speech request: when it came, from which app, the route or model asked, the
service and model that answered, whether it worked, how long it took and its estimated cost. The
details of a request say how its cost was estimated: from the length of the audio or text, from the
tokens the service counted, or from tokens worked out from the length; for a price in rupees, the
rate it was converted at; and whether the price is your own, from `[prices]`. A Deepgram request
also shows what Deepgram billed for it, read from Deepgram a few minutes after the request with the
same key; until then its details say the bill is not read yet. It can be narrowed by time, by speech
or text, by result and by app. The text and the audio of a request are never kept.

Speech that was streamed has one line, marked **Streamed** and written when it is over. Its details
give the time to the first sound, and whether the service sent the speech while it made it or in
finished pieces. A line reads **Stopped early** when the app left before the end, which does not
count as a failure; when the service failed part-way, the details say so. In the CSV file these two
results are `client_closed` and `stream_broken`. The CSV file has the columns `streamed` and `first_ms`, the
time to the first sound.

A live transcription has one line too. When another service went on with it after the first one failed,
it has a line for each, with what each heard and may have cost. A conversation with a voice agent has a line for each
stretch that was heard and each piece that was spoken; its language model is not counted.

**Usage** adds them up by service, by model, by app and by day, over the last 7, 30 or 90 days, and
can save them as a CSV file. Each chart has a table with the same numbers. Costs are estimates from each service's published
prices, or from your own in `[prices]`, except where a service reported what it billed: then the
bill counts in place of the estimate, and the total says how much of it was billed. Only Deepgram
reports a bill through its API; for the other services, their own bill is what counts. A key that
may not read Deepgram's usage keeps its estimates, and **Services** says so under the key. With
`[billing.openai]`, **What OpenAI billed** lists, for each day in UTC, what OpenAI billed for speech
to text beside the estimates of that day's OpenAI requests; OpenAI reports costs only by day, so
they do not change the totals. A price in rupees, such as Gnani's, is converted to
dollars at the rate shown under **Prices in rupees**, which can be changed there, with Undo; each
request keeps the rate it was converted at.

Requests are kept for 90 days by default; `[usage]` in [configuration.md](configuration.md#usage)
changes that, or turns the log off.

![Activity](../web/e2e/__screenshots__/visual.spec.ts/activity-desktop-light.png)

![Usage](../web/e2e/__screenshots__/visual.spec.ts/usage-desktop-light.png)

## Services and Routes

**Services** lists each speech service the gateway knows, with its models and whether a key is set.
Add a service (Groq, Deepgram, Gemini, Gnani, OpenAI, Sarvam or a server of your own), paste its key and test it with a call
that costs nothing, or turn a key off. A key typed here is saved in `secrets.toml`, next to
`config.toml`, readable by its owner only, and is never shown again.

A test of a key also reads the models the service lists for that key, and the page shows those the
gateway can use. Deepgram lists the models of the key's project, with each voice of a speech model
under it; Groq, OpenAI and a server of your own list the key's models, and of OpenAI's the page
keeps `gpt-transcribe` only. Gemini gives every key the same list,
so it shows that a model exists, not that a free key has quota left today. Gnani and Sarvam list no models,
so their test says only whether the key works. A key is tested only when
**Test** is pressed, never when the gateway starts. A speech model whose service sends its speech
while it makes it is marked, once that is `done` or `partial` in [PROVIDERS.md](../PROVIDERS.md). **Choose models** turns the models a service
serves on and off, each marked by whether its key can use it.

**Pass-through** on a service lets apps reach the service's own API with a gateway key: nothing, its speech
endpoints or everything. Each app's key then needs **May use pass-through** under Access keys. See
[pass-through.md](pass-through.md).

**Models on this computer**, below the services once "This computer" is one of them, lists the speech models
that run here with what each is good at, its size and its licence. **Download** asks for a yes to the licence;
the gateway then downloads, also when the page is closed, and the page shows how far it is. **Stop** ends a
download and **Remove** deletes a model. See [providers/local.md](providers/local.md).

**Proxies**, below the services, is for a network that lets nothing out directly. Add a proxy with its
address and, if it asks for them, a user name and a password, which are never shown again. Then choose what
every service is called through. Once there is a proxy, **Choose a proxy** on a service gives it, or one of
its keys, another way or none. The test of a key goes the way its calls go. See [proxies.md](proxies.md).

**Routes** are the names apps ask for. **Add a route** makes one: what it does, its name, the service to try
first and the one to try when that fails, and for a speech route a voice on each. It is saved at once. Each route lists services in order; the gateway tries them in
that order and moves on when one fails. The buttons next to each step move it up or down. **Add a
service** adds one to a step, and the pencil next to a service changes it or its model; the models
its key can use come first. A service whose key's last test did not list its model is marked. A
speech route also has a voice and a language for a request that names none.

**Voices** gives a voice one name that stands for a voice on each service, so an app can send
`narrator` and every service of a route answers with its own matching voice. The page says when a
voice name has no voice on a service a route uses, because a request for it skips that service.

**Languages** has two switches: finding the language of a text from its letters, and using only the
services that say they handle the language. The alphabets it looks for and the routes for each
language are shown as the settings file has them, and are changed in the file.

Every change is checked first, saved to `config.toml` with its comments kept, and used by the next
request, with no restart. The last ten changes can be undone. If the file was changed by hand since
the page read it, the page says so and changes nothing; **Reload from file** reads it again.

![Services](../web/e2e/__screenshots__/visual.spec.ts/services-desktop-light.png)

![Routes](../web/e2e/__screenshots__/visual.spec.ts/routes-desktop-light.png)

## Cloned voices

A cloned voice is made from a recording of someone, and speaks any text in their voice. The page needs a service
that makes them, which today is [Gnani](providers/gnani.md#cloned-voices). Press **Clone a voice**, record with the
microphone or add a file, give the voice a name, and say that the person in the recording agreed: without that
nothing is sent. The page says when a recording has the wrong length before it is sent.

The voice is then in the list of its model on Speak, and apps name it as their `voice`. The gateway does not keep
the recording. It keeps what the service made of it, in `speakmux.db`, and **Delete** removes that.

![Cloned voices](../web/e2e/__screenshots__/visual.spec.ts/voices-desktop-light.png)

## Access keys

An access key lets one app use the gateway. Make one for each app and give it the app's name, so
Activity and Usage can say which app sent each request. The key is shown once, when it is made: copy
it then. The gateway keeps only its fingerprint and last four characters. A key can be renamed,
turned off and on, or deleted; an app with a key that is off or deleted is refused from its next
request. Deleting cannot be undone, so turn a key off if the app may come back.

While **Require a key from apps** is on, an app with no key is refused.

![Access keys](../web/e2e/__screenshots__/visual.spec.ts/access-keys-desktop-light.png)

## Health check

Health check says whether the settings file is sound, lists each problem and how to fix it, and
shows whether each service answers. It also points out a route whose key's last test did not list
the route's model, with a link to change it on Routes. It keeps itself up to date.

**Monitoring**, at its end, lets a tool of your own, such as Prometheus, read numbers about requests, errors,
delays and cost. It is off until you turn it on. See [monitoring.md](monitoring.md).

In a version that has an address for them, **Tell the project that you use speakmux** shows the weekly
[usage counts](telemetry.md) in full beside a switch, which is off.

![Health check](../web/e2e/__screenshots__/visual.spec.ts/health-check-desktop-light.png)

## Theme, language and signing out

The theme button, at the top right of every page, moves from Light to Dark to Auto, which follows
the device. On a desktop, the button beside the name in the sidebar collapses the sidebar to its
icons and widens it again. Both choices are kept in the browser. **Sign out** ends the session on
this browser.

![Home with the sidebar collapsed](../web/e2e/__screenshots__/visual.spec.ts/home-desktop-collapsed-light.png)

The page is written in English. Every text it shows is in the message catalogue in
`web/src/i18n/locales`, ready for Hindi and Gujarati. To check a page for text that is not in the
catalogue, set the test language in the browser's console, then reload:

```js
localStorage.setItem('speakmux.language', 'pseudo');
```

`localStorage.removeItem('speakmux.language')` goes back to English.

## Accessibility

The page aims at [WCAG 2.2](https://www.w3.org/TR/WCAG22/) level AA. What is checked on every
change, in CI:

- axe finds no problem on any page, in the light and dark themes, on a desktop and a phone, and in
  every state of every building block.
- Every page works with the keyboard alone, with a visible focus ring, a skip link, and focus
  moved to the page's heading after each move. Every target is at least 44 by 44 pixels.
- No page scrolls sideways at 320 pixels wide, or with the text at 200 %. A wide table scrolls
  inside its own area, which the keyboard can reach.
- Colour is never the only sign of a state, and every pair of colours meets 4.5 to 1 for text and
  3 to 1 for shapes, in both themes.
- Loading, saving and results are read out by screen readers. Notices that hold **Undo** stay until
  they are closed. The page follows the device's setting for reduced motion.
- Each chart has a table with the same numbers.

What is not yet checked: the page has not been tried with a screen reader by a person. The checklist
below is for that.

If something in the page is hard to use, please open an issue and say which page, which browser and,
if you use one, which screen reader or other tool.

### Screen-reader checklist

Run once before each release, and note the date and the versions in this table.

| Screen reader | Browser | Done |
| --- | --- | --- |
| NVDA | Firefox, on Windows | Not yet |
| VoiceOver | Safari, on macOS | Not yet |
| VoiceOver | Safari, on iOS | Not yet |
| TalkBack | Chrome, on Android | Not yet |

With each one:

1. Sign in. The password field is named, and a wrong password is read out.
2. Move through Home by headings and by landmarks. Each page has one first-level heading, a
   navigation landmark and a main landmark.
3. Go to Speak from the menu. Focus lands on its heading, and the heading is read.
4. Speak a sample. "Speaking" and then the result are read out without moving focus.
5. On Listen, start and stop a recording. The state of the button and the words that come back are
   read out.
6. On Activity, open the details of a request and close them again. Focus returns to the button
   that opened them.
7. On Usage, reach the table under each chart, and read a row with its column names.
8. On Routes, move a step up and down with its buttons. Each button names the step and the route,
   and the new order can be read.
9. On Access keys, make a key, copy it, and close the dialog. The dialog's name and the warning
   that the key is shown once are read; focus returns to **Make a key**.
10. On Services, make a change, then use **Undo** in the notice that follows. The notice is read,
    and stays until it is closed.
11. Switch the theme. The button reads the theme now and the one it moves to.
12. On a desktop, collapse the sidebar with **Full menu**. The button is read as collapsed, and
    each page of the menu still has its name.

## Speed

Every page is measured with [Lighthouse](https://developer.chrome.com/docs/lighthouse) on each
change, in CI, signed in as the admin, with the desktop settings. It must score at least 95 in
performance, accessibility and best practices, paint its largest element within 1.5 s, shift its
layout by no more than 0.05, and block the main thread for no more than 200 ms.

On 2026-12-20 every page scored 100 in all three, with its largest paint under 0.45 s,
no layout shift, and at most 13 ms of blocking time. The CI job's summary shows the numbers of each
run.

The page sends at most 150 KB of compressed JavaScript before it shows the first page (143.9 KB on
2026-12-20), and loads the fonts for Hindi and Gujarati only when such text is on the page.
