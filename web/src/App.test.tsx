import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { App } from './App';

describe('App', () => {
  it('shows the product name as the page heading', () => {
    render(<App />);
    expect(screen.getByRole('heading', { name: 'speakmux' })).toBeInTheDocument();
  });

  it('links to the two top-level areas from the main navigation', () => {
    render(<App />);
    const nav = screen.getByRole('navigation', { name: 'Main' });
    expect(nav).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Speech-to-Text' })).toHaveAttribute(
      'href',
      '#speech-to-text',
    );
    expect(screen.getByRole('link', { name: 'Text-to-Speech' })).toHaveAttribute(
      'href',
      '#text-to-speech',
    );
  });
});
