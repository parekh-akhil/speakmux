// Sets the saved theme before the page is drawn, so it never flashes in the
// wrong one. It is a file and not an inline script so that the page's
// Content-Security-Policy needs no exception. Keep it in step with
// src/app/theme.ts.
(function () {
  var theme = 'auto';
  try {
    var saved = window.localStorage.getItem('speakmux.theme');
    if (saved === 'light' || saved === 'dark' || saved === 'auto') {
      theme = saved;
    }
  } catch (error) {
    // Storage can be blocked; Auto is then the theme.
  }
  document.documentElement.dataset.theme = theme;
})();
