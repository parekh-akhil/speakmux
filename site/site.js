/*
 * The board at the top of the page, the tabs and the Copy buttons.
 *
 * The board shows what a route does. The two texts and the times of their words are the recorded
 * answers of the provider tests to testdata/audio/en-long.wav:
 *   crates/speakmux-providers/src/groq/recordings/stt_word_timestamps.body
 *   crates/speakmux-providers/src/deepgram/recordings/stt_word_timestamps.body
 */
{
  const $ = (id) => document.getElementById(id);

  // The loudest moment of each 96th of the recording, 4 to 100.
  const PEAKS = [
    4, 4, 4, 4, 4, 4, 6, 6, 41, 34, 42, 49, 40, 30, 26, 35, 17, 46, 47, 31, 27, 15, 42, 49, 68, 53, 44, 25, 29, 24, 55,
    46, 19, 16, 4, 54, 54, 54, 52, 67, 58, 37, 33, 30, 31, 26, 34, 38, 36, 21, 4, 4, 4, 4, 4, 100, 82, 49, 42, 55, 43,
    18, 6, 62, 33, 4, 28, 40, 62, 32, 30, 39, 39, 33, 39, 64, 31, 30, 10, 5, 30, 35, 45, 31, 43, 39, 31, 22, 26, 15, 8,
    4, 4, 4, 25, 4,
  ];
  // Each word, and the second it starts at.
  const words = (text, starts) => text.split(' ').map((word, i) => [word, starts[i]]);
  const SERVICES = {
    groq: {
      model: 'groq/whisper-large-v3',
      failed: 'groq/whisper-large-v3 provider_quota',
      state: 'Out of quota',
      note: 'the text is Groq’s real answer to this recording, word for word.',
      words: words(
        'speech recognition turns spoken word into text a good system handles accent background noise and people who changes language in the middle of the sentence',
        [
          0.48, 1.28, 2.04, 2.58, 3.3, 3.6, 3.96, 4.46, 4.8, 5.12, 5.54, 6, 7.04, 7.72, 8.16, 8.56, 9.08, 9.3, 9.72,
          10.34, 10.64, 10.86, 11.04, 11.24, 11.3,
        ],
      ),
    },
    deepgram: {
      model: 'deepgram/nova-3',
      // A service that cannot be reached is asked twice before the route moves on.
      failed: 'deepgram/nova-3 provider_error, deepgram/nova-3 provider_error',
      state: 'Down',
      note: 'the text is Deepgram’s real answer to this recording, word for word.',
      words: words(
        'Speech recognition turns a spoken word into text. A good system handles accent, background noise, and people who changes language in the middle of the sentence.',
        [
          0.88, 1.36, 2.08, 2.56, 2.96, 3.36, 3.6, 4, 4.64, 4.88, 5.12, 5.52, 6, 7.28, 7.76, 8.4, 8.64, 9.04, 9.28,
          9.68, 10.32, 10.64, 10.8, 11.04, 11.2, 11.44,
        ],
      ),
    },
    local: {
      model: 'local/whisper-turbo',
      note: 'here the text is what was said, because we have no recorded answer of this model.',
      words: words(
        'Speech recognition turns spoken words into text. A good system handles accents, background noise, and people who change language in the middle of a sentence.',
        [
          0.88, 1.36, 2.08, 2.96, 3.36, 3.6, 4, 4.64, 4.88, 5.12, 5.52, 6, 7.28, 7.76, 8.4, 8.64, 9.04, 9.28, 9.68,
          10.32, 10.64, 10.8, 11.04, 11.2, 11.44,
        ],
      ),
    },
  };

  const board = $('board');
  const lanes = [...$('lanes').children];
  const works = { groq: false, deepgram: true, local: true };
  let audio;
  let spans = [];
  let current;

  $('wave').innerHTML = PEAKS.map((peak) => `<i style="height:${peak}%"></i>`).join('');
  const bars = [...$('wave').children];

  const show = () => {
    let answered = false;
    const tried = [];
    for (const lane of lanes) {
      const { id } = lane.dataset;
      const service = SERVICES[id];
      const state = lane.querySelector('.state');
      const button = lane.querySelector('.switch');
      button?.setAttribute('aria-checked', works[id]);
      if (!works[id]) {
        lane.className = 'off';
        state.textContent = service.state;
        if (!answered) tried.push(service.failed);
      } else if (answered) {
        lane.className = 'idle';
        state.textContent = 'Waits its turn';
      } else {
        answered = true;
        current = service;
        lane.className = 'on';
        state.textContent = 'Answers';
        tried.push(`${service.model} ok`);
      }
      // Nothing is asked after the service that answered, so no line goes past it.
      lane.classList.toggle('after', answered && lane.className !== 'on');
    }
    $('tried').textContent = tried.join(', ');
    $('note').textContent = `Switch a service off and see who answers. The switches are a simulation; ${current.note}`;
    $('text').replaceChildren(
      ...current.words.flatMap(([word]) => {
        const span = document.createElement('span');
        span.textContent = word;
        return [span, ' '];
      }),
    );
    spans = [...$('text').children];
    follow();
  };

  const follow = () => {
    const time = audio?.currentTime ?? 0;
    const last = current.words.findLastIndex(([, start]) => start <= time);
    spans.forEach((span, i) => {
      span.classList.toggle('said', i <= last);
      span.classList.toggle('now', i === last && board.classList.contains('playing'));
    });
    bars.forEach((bar, i) => bar.classList.toggle('said', i / bars.length <= time / (audio?.duration || 12.63)));
    if (board.classList.contains('playing')) requestAnimationFrame(follow);
  };

  const playing = (on) => {
    if (board.classList.contains('playing') === on) return;
    board.classList.toggle('playing', on);
    $('play').setAttribute('aria-label', on ? 'Pause the recording' : 'Play the recording');
    if (on) requestAnimationFrame(follow);
    else follow();
  };

  $('play').addEventListener('click', () => {
    if (!audio) {
      audio = new Audio('audio/recording.wav');
      audio.addEventListener('play', () => playing(true));
      audio.addEventListener('pause', () => playing(false));
      audio.addEventListener('ended', () => {
        audio.currentTime = 0;
        playing(false);
      });
    }
    if (audio.paused) audio.play().catch(() => playing(false));
    else audio.pause();
  });

  for (const lane of lanes) {
    lane.querySelector('.switch')?.addEventListener('click', () => {
      works[lane.dataset.id] = !works[lane.dataset.id];
      show();
    });
  }
  show();

  for (const group of document.querySelectorAll('[data-tabs]')) {
    const tabs = [...group.querySelectorAll('[role=tab]')];
    const pick = (tab, focus) => {
      for (const other of tabs) {
        const on = other === tab;
        other.setAttribute('aria-selected', on);
        other.tabIndex = on ? 0 : -1;
        $(other.getAttribute('aria-controls')).hidden = !on;
      }
      if (focus) tab.focus();
    };
    tabs.forEach((tab, i) => {
      tab.addEventListener('click', () => pick(tab));
      tab.addEventListener('keydown', (event) => {
        const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
        if (step) pick(tabs[(i + step + tabs.length) % tabs.length], true);
      });
    });
    if (group.id === 'install') {
      const system = navigator.userAgent;
      if (/Windows/.test(system)) pick($('t-win'));
      else if (/Mac OS X/.test(system) && !/iPhone|iPad/.test(system)) pick($('t-mac'));
    }

    for (const copy of group.querySelectorAll('.copy')) {
      const label = copy.textContent;
      copy.addEventListener('click', async () => {
        try {
          await navigator.clipboard.writeText(
            copy.dataset.copy ?? group.querySelector('pre:not([hidden])').textContent,
          );
          copy.textContent = 'Copied';
        } catch {
          copy.textContent = 'Your browser did not allow it';
        }
        setTimeout(() => (copy.textContent = label), 2000);
      });
    }
  }
}
