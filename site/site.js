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

  // Safari plays a file only from a server that can send a part of it, and not every host can. So the whole recording
  // is loaded first, when someone gets near the button.
  let recording = 'audio/recording.wav';
  const load = async () => {
    const answer = await fetch(recording);
    if (answer.ok) recording = URL.createObjectURL(await answer.blob());
  };
  new IntersectionObserver((seen, watch) => {
    if (!seen.some((entry) => entry.isIntersecting)) return;
    watch.disconnect();
    load().catch(() => {}); // the button still tries the file itself
  }).observe(board);

  $('play').addEventListener('click', () => {
    if (!audio) {
      audio = new Audio(recording);
      audio.addEventListener('play', () => playing(true));
      audio.addEventListener('pause', () => playing(false));
      audio.addEventListener('ended', () => {
        audio.currentTime = 0;
        playing(false);
      });
    }
    if (audio.paused) {
      audio.play().catch(() => {
        playing(false);
        audio = undefined; // the next press takes the loaded recording
      });
    } else audio.pause();
  });

  for (const lane of lanes) {
    lane.querySelector('.switch')?.addEventListener('click', () => {
      works[lane.dataset.id] = !works[lane.dataset.id];
      show();
    });
  }
  show();

  // The sound goes down the route, turns round at a service that failed and ends at the one that answers.
  const calm = matchMedia('(prefers-reduced-motion: reduce)');
  const ball = document.createElement('i');
  ball.className = 'ball';
  $('lanes').append(ball);
  const travel = () => {
    if (calm.matches) return;
    const steps = [[0, -10]];
    for (const lane of lanes) {
      const middle = lane.offsetTop + lane.offsetHeight / 2 - 9;
      steps.push([0, middle], [32, middle]);
      if (lane.className === 'on') break;
      steps.push([0, middle]);
    }
    const last = steps.length - 1;
    ball.animate(
      steps.map(([x, y], i) => ({
        transform: `translate(${x}px,${y}px) scale(${i === last ? 1.5 : 1})`,
        opacity: i === 0 ? 0 : 1,
      })),
      { duration: 330 * last, easing: 'linear' },
    );
  };
  for (const lane of lanes) lane.querySelector('.switch')?.addEventListener('click', travel);

  // Things that move once, when they come into view.
  const once = (element, act) => {
    if (calm.matches || !element) return;
    element.classList.add('waits');
    const watch = new IntersectionObserver(
      ([entry]) => {
        if (!entry.isIntersecting) return;
        watch.disconnect();
        element.classList.remove('waits');
        element.classList.add('starts');
        act?.();
      },
      { threshold: 0.3 },
    );
    watch.observe(element);
  };
  for (const list of document.querySelectorAll('.hello,.chat')) {
    list.querySelectorAll('li').forEach((item, i) => item.style.setProperty('--i', i + 1));
    once(list);
  }
  once(board, travel);

  const copies = (button, text) => {
    const label = button.textContent;
    button.addEventListener('click', async () => {
      try {
        await navigator.clipboard.writeText(text());
        button.textContent = 'Copied';
      } catch {
        button.textContent = 'Your browser did not allow it';
      }
      setTimeout(() => (button.textContent = label), 2000);
    });
  };
  copies($('line-copy'), () => $('line').textContent);
  for (const button of document.querySelectorAll('.copy-one')) copies(button, () => button.dataset.copy);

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
      // The first screen shows the line of the visitor's own system.
      if (/Windows/.test(navigator.userAgent)) {
        pick($('t-win'));
        $('line').textContent = $('p-win').textContent;
      }
    }

    for (const button of group.querySelectorAll('.copy')) {
      copies(button, () => group.querySelector('pre:not([hidden])').textContent);
    }
  }
}
