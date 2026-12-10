/**
 * Root component of the speakmux dashboard shell.
 *
 * Renders the product name, a main navigation to the two top-level areas
 * (speech-to-text and text-to-speech) and a note that the dashboard itself
 * is not built yet. The links are plain anchors until routing is introduced.
 */
export function App() {
  return (
    <main>
      <h1>speakmux</h1>
      <nav aria-label="Main">
        <a href="#speech-to-text">Speech-to-Text</a> <a href="#text-to-speech">Text-to-Speech</a>
      </nav>
      <p>The dashboard arrives in milestone 3.</p>
    </main>
  );
}
