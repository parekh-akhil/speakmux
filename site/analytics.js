/*
 * Google Analytics, asked first. This file is on the site only when the build gets a measurement ID.
 *
 * Nothing is asked of Google and nothing is stored before the visitor says yes. The answer is kept in this browser and
 * can be changed on the privacy page. A browser that sends Global Privacy Control has answered already: no.
 */
{
  const { id, privacy } = document.currentScript.dataset;
  const KEY = 'speakmux-analytics';
  const DAYS_90 = 90 * 24 * 60 * 60;
  const refused = navigator.globalPrivacyControl === true;

  // A browser can refuse to store anything. Then the answer holds for this page.
  let answer;
  try {
    answer = localStorage.getItem(KEY);
  } catch {}
  const keep = (value) => {
    answer = value;
    try {
      localStorage.setItem(KEY, value);
    } catch {}
  };

  let started = false;
  const start = () => {
    window[`ga-disable-${id}`] = false;
    if (started) return;
    started = true;
    window.dataLayer = window.dataLayer ?? [];
    window.gtag = function () {
      window.dataLayer.push(arguments); // Google's script reads the arguments object, not an array
    };
    window.gtag('js', new Date());
    window.gtag('config', id, {
      allow_google_signals: false,
      allow_ad_personalization_signals: false,
      cookie_expires: DAYS_90,
    });
    const script = document.createElement('script');
    script.async = true;
    script.src = `https://www.googletagmanager.com/gtag/js?id=${id}`;
    document.head.append(script);
  };

  const stop = () => {
    window[`ga-disable-${id}`] = true;
    // Google sets its cookies for the widest domain it can, so they are removed from each.
    const parts = location.hostname.split('.');
    const domains = ['', ...parts.map((_, i) => `;domain=${parts.slice(i).join('.')}`)];
    for (const name of document.cookie.split('; ').map((cookie) => cookie.split('=')[0])) {
      if (!/^_ga(_|$)/.test(name)) continue;
      for (const domain of domains) document.cookie = `${name}=;path=/;max-age=0${domain}`;
    }
  };

  const button = (text, act) => {
    const element = document.createElement('button');
    element.type = 'button';
    element.textContent = text;
    element.addEventListener('click', act);
    return element;
  };

  let bar;
  const choose = (yes) => {
    keep(yes ? 'yes' : 'no');
    if (yes) start();
    else stop();
    bar?.remove();
    show();
  };

  // The switch on the privacy page.
  const place = document.getElementById('analytics-choice');
  const show = () => {
    if (!place) return;
    const on = answer === 'yes' && !refused;
    const text = document.createElement('p');
    text.setAttribute('role', 'status');
    text.textContent = refused
      ? 'Your browser asks sites not to track you, so Google Analytics is off here.'
      : `Google Analytics is ${on ? 'on' : 'off'} in this browser.`;
    place.replaceChildren(text);
    if (!refused) place.append(button(on ? 'Turn it off' : 'Turn it on', () => choose(!on)));
  };

  if (refused) stop();
  else if (answer === 'yes') start();
  else if (answer !== 'no') {
    bar = document.createElement('section');
    bar.className = 'consent';
    bar.setAttribute('aria-label', 'Visitor statistics');
    const text = document.createElement('p');
    text.append('May this site count your visit with Google Analytics? It uses cookies. ');
    const more = document.createElement('a');
    more.href = privacy;
    more.textContent = 'What it collects';
    text.append(more);
    const buttons = document.createElement('div');
    buttons.append(
      button('No', () => choose(false)),
      button('Yes', () => choose(true)),
    );
    bar.append(text, buttons);
    document.body.append(bar);
  }
  show();
}
