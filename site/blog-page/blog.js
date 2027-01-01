/* The blog: Copy buttons, and the part of the page you are at. It can be read without either. */
{
  const copies = (button, text) =>
    button.addEventListener('click', async () => {
      try {
        await navigator.clipboard.writeText(text());
        button.textContent = 'Copied';
      } catch {
        button.textContent = 'Not allowed';
      }
      setTimeout(() => (button.textContent = 'Copy'), 2000);
    });

  for (const button of document.querySelectorAll('[data-copy]')) copies(button, () => button.dataset.copy);
  for (const block of document.querySelectorAll('.words pre')) {
    const box = document.createElement('div');
    const copy = document.createElement('button');
    box.className = 'with-copy';
    copy.className = 'copy';
    copy.type = 'button';
    copy.textContent = 'Copy';
    block.replaceWith(box);
    box.append(block, copy);
    block.tabIndex = 0;
    copies(copy, () => block.textContent);
  }

  const parts = [...document.querySelectorAll('.parts a')];
  if (parts.length) {
    const headings = parts.map((link) => document.getElementById(decodeURIComponent(link.hash.slice(1))));
    const mark = () => {
      const at = headings.findLastIndex((heading) => heading.getBoundingClientRect().top < 140);
      parts.forEach((link, i) => link.classList.toggle('here', i === Math.max(0, at)));
    };
    addEventListener('scroll', mark, { passive: true });
    mark();
  }
}
