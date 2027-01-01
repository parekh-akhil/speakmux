/*
 * The pictures of the blog, drawn from the shapes of the landing page: speech bubbles, faces, coral bars for sound and
 * green words for text. They have no ground of their own, so they sit on the colour of their post in both themes.
 * Every picture is 600 by 420. The words in them are for the eye only: the page says the same in its text.
 */
const INK = '#1b1f2e';
const CORAL = '#ee5f3e';
const MINT = '#a8f0d6';

// The bars of a sound. The heights repeat, so a picture is the same in every build.
const HEIGHTS = [0.3, 0.62, 0.9, 0.5, 1, 0.72, 0.4, 0.84, 0.58, 0.95, 0.35, 0.7];
const bars = (x, y, count, height, { gap = 12, width = 7, color = CORAL, flat = false, from = 0 } = {}) =>
  Array.from({ length: count }, (_, i) => {
    const h = flat ? width : Math.round(height * HEIGHTS[(i + from) % HEIGHTS.length]);
    return `<rect x="${x + i * gap}" y="${y - h / 2}" width="${width}" height="${h}" rx="${width / 2}" fill="${color}"/>`;
  }).join('');

// A bubble whose sharp corner points at who speaks.
const bubble = (x, y, w, h, { right = false, color = '#fff' } = {}) => {
  const [l, r] = right ? [26, 8] : [8, 26];
  return `<path fill="${color}" d="M${x + 26} ${y}H${x + w - 26}a26 26 0 0 1 26 26V${y + h - r}a${r} ${r} 0 0 1-${r} ${r}H${x + l}a${l} ${l} 0 0 1-${l}-${l}V${y + 26}a26 26 0 0 1 26-26z"/>`;
};

const text = (x, y, words, { size = 24, color = INK, anchor = 'start', mono = false, weight = 650 } = {}) =>
  `<text x="${x}" y="${y}" font-family="${mono ? "'JetBrains Mono',monospace" : 'Figtree,sans-serif'}" font-size="${size}" font-weight="${weight}" fill="${color}" text-anchor="${anchor}">${words}</text>`;

// Words that were written down. The widths are given, because nothing here can measure a letter.
const words = (x, y, list) => {
  let at = x;
  return list
    .map(([word, width]) => {
      const part = `<rect x="${at}" y="${y}" width="${width}" height="42" rx="11" fill="${MINT}"/>${text(at + width / 2, y + 29, word, { anchor: 'middle' })}`;
      at += width + 7;
      return part;
    })
    .join('');
};

const SKINS = { rose: '#ffb9a6', leaf: '#a8f0d6', sky: '#cfd8ff' };
const face = (x, y, skin, size = 84) => {
  const s = size / 84;
  const radius = { rose: 42, leaf: 34, sky: 30 }[skin];
  return `<g transform="translate(${x} ${y}) scale(${s})"><rect width="84" height="84" rx="${radius}" fill="${SKINS[skin]}"/><circle cx="29" cy="35" r="5.5" fill="${INK}"/><circle cx="55" cy="35" r="5.5" fill="${INK}"/><path d="M31 50h22a11 11 0 0 1-22 0z" fill="${INK}"/></g>`;
};
// speakmux itself: its mouth is the logo.
const mux = (x, y, size = 84, body = INK, line = '#fff') =>
  `<g transform="translate(${x} ${y}) scale(${size / 84})"><rect width="84" height="84" rx="25" fill="${body}"/><circle cx="28" cy="33" r="5.5" fill="${line}"/><circle cx="56" cy="33" r="5.5" fill="${line}"/>${[8, 18, 24, 15, 7].map((h, i) => `<rect x="${24 + i * 8.2}" y="${57 - h / 2}" width="3.6" height="${h}" rx="1.8" fill="${line}"/>`).join('')}</g>`;

const svg = (body) => `<svg viewBox="0 0 600 420" aria-hidden="true">${body}</svg>`;

export const COVERS = {
  // A voice that falls silent, and another one that goes on.
  silence: {
    ground: 'coral',
    art: svg(
      `${bars(22, 226, 15, 190, { gap: 14, width: 9, color: 'currentColor' })}` +
        `${bars(232, 226, 9, 0, { gap: 14, width: 9, color: 'currentColor', flat: true })}` +
        `${bars(358, 226, 16, 220, { gap: 14, width: 9, color: '#fff', from: 2 })}` +
        `${bubble(22, 40, 118, 62)}${text(81, 80, 'tts-1', { anchor: 'middle', mono: true, size: 23 })}` +
        `<path d="M294 150v52" stroke="currentColor" stroke-width="3" stroke-linecap="round"/>${text(294, 134, 'January 6', { anchor: 'middle', size: 22, color: 'currentColor' })}` +
        `${bubble(392, 352, 186, 58, { right: true, color: INK })}${text(485, 389, 'your own API', { anchor: 'middle', size: 22, color: '#fff' })}`,
    ),
  },
  // Someone asks an agent, and it can speak.
  agent: {
    ground: 'mint',
    art: svg(
      `${bubble(222, 26, 356, 76, { right: true, color: INK })}${text(400, 72, 'Read this page to me.', { anchor: 'middle', color: '#fff' })}` +
        `${bubble(122, 130, 330, 108)}${bars(150, 184, 23, 74)}${mux(22, 154)}` +
        `${bubble(222, 266, 356, 108, { right: true, color: INK })}${text(250, 307, 'Write down this call.', { color: '#fff' })}${bars(250, 342, 25, 30, { color: '#ff7a5c', from: 3 })}`,
    ),
  },
  // A conversation: sound goes in, words come out, and the other way round.
  talk: {
    ground: 'blue',
    art: svg(
      `${face(18, 62, 'rose')}${bubble(118, 36, 300, 110)}${bars(144, 91, 21, 72)}` +
        `${bubble(146, 180, 336, 96, { right: true })}${words(170, 207, [
          ['It', 44],
          ['is', 44],
          ['sunny', 88],
          ['today.', 90],
        ])}${mux(498, 192)}` +
        `${face(18, 322, 'rose')}${bubble(118, 310, 214, 96)}${bars(144, 358, 14, 60, { from: 5 })}`,
    ),
  },
  // Four ways to one voice.
  routes: {
    ground: 'dark',
    art: svg(
      [
        ['LiteLLM', 58],
        ['OpenRouter', 158],
        ['Bifrost', 258],
        ['speakmux', 358],
      ]
        .map(
          ([name, y], i) =>
            `<path d="M216 ${y}H270C340 ${y} 330 208 400 208" fill="none" stroke="${i === 3 ? '#3f5cf0' : '#59617a'}" stroke-width="7"/><circle cx="216" cy="${y}" r="9" fill="${i === 3 ? '#3f5cf0' : '#59617a'}"/>` +
            `<rect x="18" y="${y - 29}" width="184" height="58" rx="29" fill="${i === 3 ? '#3350e8' : '#2b3147'}"/>${text(110, y + 8, name, { anchor: 'middle', color: '#fff', size: 23 })}`,
        )
        .join('') + `${bubble(400, 142, 184, 132)}${bars(424, 208, 12, 92)}`,
    ),
  },
  // Speech that stays in the house.
  house: {
    ground: 'sky',
    art: svg(
      `<path d="M52 196 288 42a22 22 0 0 1 24 0l236 154" fill="none" stroke="${INK}" stroke-width="20" stroke-linecap="round" stroke-linejoin="round"/>` +
        `<path d="M92 182 292 52a14 14 0 0 1 16 0l200 130v198a24 24 0 0 1-24 24H116a24 24 0 0 1-24-24z" fill="#fff"/>` +
        `${bars(214, 168, 15, 84, { gap: 12 })}${face(134, 248, 'leaf', 96)}${face(252, 248, 'rose', 96)}${mux(370, 248, 96)}`,
    ),
  },
};
