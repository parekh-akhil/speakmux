/*
 * The conversation at the top of the page. People say things in several languages; the sound in their speech
 * bubbles turns into words, one word at a time. The gateway answers the other way round: its words turn into sound.
 *
 * It is an illustration, and the page says so. Each line uses a service that lists the language. It stands still for
 * people who ask their device for less motion, stops with the Pause button, and rests while it is out of sight.
 */
{
  const stage = document.getElementById('talk');
  const pause = document.getElementById('talk-pause');
  const calm = matchMedia('(prefers-reduced-motion: reduce)');

  // `says` is split into the words that turn over one by one. `join` is what stands between them.
  const LINES = [
    { who: 'rose', lang: 'es', name: 'Spanish', says: '¿Nos vemos a las ocho?', by: 'Groq' },
    {
      who: 'leaf',
      lang: 'ar',
      name: 'Arabic',
      says: 'أين أقرب محطة قطار؟',
      down: 'Groq is out of quota',
      by: 'Deepgram',
    },
    { who: 'mux', lang: 'en', name: 'English', says: 'Your taxi is outside.', by: 'Gemini' },
    { who: 'sky', lang: 'ja', name: 'Japanese', says: '雨が|降りそう|です。', join: '', by: 'Gemini' },
    { who: 'rose', lang: 'hi', name: 'Hindi', says: 'चाय तैयार है।', by: 'this computer, offline' },
    { who: 'mux', lang: 'de', name: 'German', says: 'Der Zug kommt in fünf Minuten.', by: 'Deepgram' },
    { who: 'leaf', lang: 'ko', name: 'Korean', says: '회의가 몇 시예요?', by: 'Deepgram' },
  ];
  const SHOWN = 3;

  const make = (tag, name, ...children) => {
    const element = document.createElement(tag);
    element.className = name;
    element.append(...children);
    return element;
  };

  // The sound of one word: as many bars as it has room for, each with a height and a pace of its own.
  const sound = (word) =>
    make(
      'i',
      'bars',
      ...Array.from({ length: Math.max(3, Math.min(12, Math.round(word.length * (/[\u3000-\u9fff\uac00-\ud7af]/.test(word) ? 2.4 : 1.3)))) }, (_, i) => {
        const bar = document.createElement('b');
        const wave = Math.abs(Math.sin((i + word.length) * 2.3));
        bar.style.cssText = `height:${34 + wave * 62}%;animation-duration:${430 + wave * 320}ms;animation-delay:-${i * 97}ms`;
        return bar;
      }),
    );

  const row = (line) => {
    const speaks = line.who === 'mux';
    const { join = ' ' } = line;
    const words = line.says.split(line.join === '' ? '|' : ' ').map((word) => {
      const text = make('span', 'word', word);
      return make('span', 'turn', sound(word), text);
    });
    const text = make('p', 'says', ...words.flatMap((word) => [word, join]));
    text.lang = line.lang;
    if (line.lang === 'ar') text.dir = 'rtl';
    const tag = make('p', 'tag');
    const face = make('span', `face ${line.who}`, make('i', 'eyes'), make('i', 'mouth'));
    const element = make('div', `row ${speaks ? 'aloud' : 'heard'}`, face, make('div', 'bubble', text, tag));
    return { element, words, tag, face, line, speaks };
  };

  // Every line ends like this. The still picture shows nothing but such lines.
  const finish = ({ element, words, tag, line, speaks }) => {
    for (const word of words) word.classList.add('done');
    element.classList.add('over');
    tag.textContent = speaks ? `${line.name}, read aloud by ${line.by}` : `${line.name}, written down by ${line.by}`;
  };

  let running = false;
  let wake;
  const wait = async (ms) => {
    await new Promise((resolve) => setTimeout(resolve, ms));
    while (!running) await new Promise((resolve) => (wake = resolve));
  };

  // The rows that stay glide up to where they are now; only transforms move.
  const add = (next) => {
    const rows = [...stage.children];
    const before = rows.map((element) => element.offsetTop);
    stage.append(next);
    // The oldest go: past three, and on a phone when their long words leave no room for them.
    while (rows.length >= SHOWN || (rows.length && rows[0].offsetTop < stage.offsetTop)) {
      rows.shift().remove();
      before.shift();
    }
    rows.forEach((element, i) => {
      const from = before[i] - element.offsetTop;
      element.animate([{ transform: `translateY(${from}px)` }, { transform: 'none' }], {
        duration: 520,
        easing: 'cubic-bezier(.22,1,.36,1)',
      });
    });
  };

  const play = async (line) => {
    const now = row(line);
    now.tag.textContent = now.speaks ? `Your app sends ${line.name} text` : `Someone speaks ${line.name}`;
    now.element.classList.add('new');
    add(now.element);
    await wait(900);
    if (line.down) {
      now.tag.textContent = line.down;
      now.tag.classList.add('down');
      await wait(1100);
      now.tag.classList.remove('down');
      now.tag.textContent = `${line.by} takes over`;
      await wait(700);
    }
    now.face.classList.toggle('talks', now.speaks);
    for (const word of now.words) {
      word.classList.add('done');
      await wait(330);
    }
    now.face.classList.remove('talks');
    finish(now);
    await wait(1500);
  };

  const still = () => {
    stage.replaceChildren(
      ...LINES.slice(0, SHOWN).map((line) => {
        const done = row(line);
        finish(done);
        return done.element;
      }),
    );
    while (stage.children.length > 1 && stage.firstChild.offsetTop < stage.offsetTop) stage.firstChild.remove();
  };

  let paused = false;
  let seen = false;
  const settle = () => {
    running = !paused && seen && !document.hidden && !calm.matches;
    stage.classList.toggle('rests', !running);
    if (running) {
      wake?.();
      wake = undefined;
    }
  };

  still();
  document.fonts?.ready.then(() => stage.querySelector('.new') || still());
  pause.hidden = calm.matches;
  calm.addEventListener('change', () => {
    pause.hidden = calm.matches;
    settle();
  });
  pause.addEventListener('click', () => {
    paused = !paused;
    pause.textContent = paused ? 'Play the animation' : 'Pause the animation';
    settle();
  });
  document.addEventListener('visibilitychange', settle);
  new IntersectionObserver(([entry]) => {
    seen = entry.isIntersecting;
    settle();
  }).observe(stage);

  (async () => {
    await document.fonts?.ready;
    await wait(1200);
    for (let i = SHOWN; ; i = (i + 1) % LINES.length) await play(LINES[i]);
  })();
}
