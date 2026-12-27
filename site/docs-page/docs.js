/* The docs: search, Copy buttons, the menu on a small screen, and the part of the page you are at. */
{
  const search = document.getElementById('search');
  const input = document.getElementById('search-text');
  const found = document.getElementById('search-found');
  let picked = 0;

  // The text of all guides is loaded when someone first goes to the search.
  let loading;
  const load = () =>
    (loading ??= new Promise((done, failed) => {
      const script = document.createElement('script');
      script.src = `${search.dataset.up}search-index.js`;
      script.onload = done;
      script.onerror = failed;
      document.head.append(script);
    }));

  const find = (text) => {
    const terms = text.toLowerCase().split(/\s+/).filter(Boolean);
    if (!terms.length) return [];
    return window.speakmuxDocs
      .map((entry) => {
        const [, page, heading, body] = entry.map((part) => part.toLowerCase());
        let score = 0;
        for (const term of terms) {
          const inBody = body.split(term).length - 1;
          const here = (heading.includes(term) ? 12 : 0) + (page.includes(term) ? 6 : 0) + Math.min(inBody, 5);
          if (!here) return [0];
          score += here;
        }
        return [score, entry];
      })
      .filter(([score]) => score)
      .sort((a, b) => b[0] - a[0])
      .slice(0, 12)
      .map(([, entry]) => ({ entry, terms }));
  };

  // The text with the words that were looked for marked, never as HTML.
  const marked = (text, terms) => {
    const pattern = new RegExp(`(${terms.map((term) => term.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('|')})`, 'gi');
    return text.split(pattern).map((part, i) => {
      if (i % 2 === 0) return part;
      const mark = document.createElement('mark');
      mark.textContent = part;
      return mark;
    });
  };
  const around = (body, terms) => {
    const low = body.toLowerCase();
    const at = Math.max(0, ...terms.map((term) => low.indexOf(term)));
    const from = at < 60 ? 0 : body.indexOf(' ', at - 50) + 1;
    return `${from ? '… ' : ''}${body.slice(from, from + 150)}${body.length > from + 150 ? ' …' : ''}`;
  };

  const pick = (to) => {
    const rows = [...found.querySelectorAll('[role=option]')];
    if (!rows.length) return;
    picked = (to + rows.length) % rows.length;
    rows.forEach((row, i) => row.setAttribute('aria-selected', i === picked));
    input.setAttribute('aria-activedescendant', rows[picked].id);
    rows[picked].scrollIntoView({ block: 'nearest' });
  };
  const close = () => {
    found.hidden = true;
    input.setAttribute('aria-expanded', 'false');
    input.removeAttribute('aria-activedescendant');
  };
  const show = async () => {
    const text = input.value;
    if (!text.trim()) return close();
    try {
      await load();
    } catch {
      loading = undefined;
      found.innerHTML = '<li class="none">The search could not be loaded. Try again.</li>';
      found.hidden = false;
      return;
    }
    if (text !== input.value) return;
    const results = find(text);
    found.replaceChildren(
      ...results.map(({ entry: [url, page, heading, body], terms }, i) => {
        const row = document.createElement('li');
        row.id = `found-${i}`;
        row.setAttribute('role', 'option');
        const link = document.createElement('a');
        link.href = search.dataset.up + url;
        link.tabIndex = -1;
        const title = document.createElement('b');
        title.append(...marked(url.includes('#') ? `${page}: ${heading}` : page, terms));
        const text = document.createElement('small');
        text.append(...marked(around(body, terms), terms));
        link.append(title, text);
        row.append(link);
        return row;
      }),
    );
    if (!results.length) {
      const none = document.createElement('li');
      none.className = 'none';
      none.textContent = `Nothing found for “${text}”. Try fewer or other words.`;
      found.append(none);
    }
    found.hidden = false;
    input.setAttribute('aria-expanded', 'true');
    pick(0);
  };

  input.addEventListener('focus', () => load().catch(() => (loading = undefined)));
  input.addEventListener('input', show);
  input.addEventListener('keydown', (event) => {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      pick(picked + (event.key === 'ArrowDown' ? 1 : -1));
    } else if (event.key === 'Enter') {
      found.querySelector('[aria-selected=true] a')?.click();
    } else if (event.key === 'Escape') {
      close();
    }
  });
  found.addEventListener('click', (event) => event.target.closest('a') && close());
  document.addEventListener('click', (event) => search.contains(event.target) || close());
  document.addEventListener('keydown', (event) => {
    if (event.key === '/' && !/^(INPUT|TEXTAREA)$/.test(document.activeElement.tagName)) {
      event.preventDefault();
      input.focus();
    }
  });

  for (const block of document.querySelectorAll('main pre')) {
    const box = document.createElement('div');
    const copy = document.createElement('button');
    box.className = 'with-copy';
    copy.className = 'copy';
    copy.type = 'button';
    copy.textContent = 'Copy';
    block.replaceWith(box);
    box.append(block, copy);
    block.tabIndex = 0;
    copy.addEventListener('click', async () => {
      try {
        await navigator.clipboard.writeText(block.textContent);
        copy.textContent = 'Copied';
      } catch {
        copy.textContent = 'Not allowed';
      }
      setTimeout(() => (copy.textContent = 'Copy'), 2000);
    });
  }

  // On a small screen the menu starts closed.
  const wide = matchMedia('(min-width: 900px)');
  const menu = document.getElementById('menu');
  const fit = () => (menu.open = wide.matches);
  wide.addEventListener('change', fit);
  fit();
  menu.querySelector('[aria-current]')?.scrollIntoView({ block: 'nearest' });

  const parts = [...document.querySelectorAll('.parts a')];
  if (parts.length) {
    const headings = parts.map((link) => document.getElementById(decodeURIComponent(link.hash.slice(1))));
    const mark = () => {
      const at = Math.max(
        0,
        headings.findLastIndex((heading) => heading.getBoundingClientRect().top < 120),
      );
      parts.forEach((link, i) => link.classList.toggle('here', i === at));
    };
    addEventListener('scroll', mark, { passive: true });
    mark();
  }
}
