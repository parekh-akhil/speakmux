// Sets the saved theme, and whether the sidebar was collapsed, before the
// page is drawn, so it never flashes in the wrong theme or jumps from one
// sidebar to the other. It is a file and not an inline script so that the
// page's Content-Security-Policy needs no exception. Keep it in step with
// src/app/theme.ts and src/app/sidebar.ts.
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
(function () {
  try {
    if (window.localStorage.getItem('speakmux.sidebar') === 'collapsed') {
      document.documentElement.dataset.sidebar = 'collapsed';
    }
  } catch (error) {
    // Storage can be blocked; the sidebar is then wide on a desktop.
  }
})();
