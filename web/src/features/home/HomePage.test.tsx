import { screen } from '@testing-library/react';
import { http, HttpResponse } from 'msw';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { admin, gateway, resetAdmin } from '../../test/gateway';
import { renderAt } from '../../test/render';

beforeAll(() => gateway.listen({ onUnhandledFrame: 'error' }));
afterEach(() => {
  gateway.resetHandlers();
  resetAdmin();
});
afterAll(() => gateway.close());

const cards = () => screen.queryByRole('heading', { name: 'Turn text into speech' });

describe('Home', () => {
  it.each(['status', 'problems', 'health', 'usage'])(
    'draws what is below the title only when the answer of %s is in, so nothing jumps',
    async (late) => {
      let answer = () => {};
      const asked = new Promise<void>((told) => {
        gateway.use(
          http.get(`*/admin/api/${late}`, async () => {
            told();
            await new Promise<void>((go) => (answer = go));
            // Without a response, the handler that knows the answer is next.
          }),
        );
      });
      renderAt('/');
      await screen.findByRole('heading', { level: 1, name: /Your speech gateway/ });
      await asked;
      await new Promise((resolve) => setTimeout(resolve, 100));
      expect(cards()).toBeNull();
      answer();
      expect(await screen.findByRole('heading', { name: 'Turn text into speech' })).toBeVisible();
    },
  );

  it('does not wait for an answer that fails', async () => {
    gateway.use(http.get('*/admin/api/problems', () => HttpResponse.json({}, { status: 500 })));
    renderAt('/');
    expect(await screen.findByRole('heading', { name: 'Turn text into speech' })).toBeVisible();
    // The panel asks again when it appears, and the page stays all the same.
    for (let look = 0; look < 20; look++) {
      await new Promise((resolve) => setTimeout(resolve, 10));
      expect(cards()).toBeVisible();
    }
  });

  it('shows the steps left above the cards', async () => {
    admin.status = {
      ...admin.status,
      checklist: [{ id: 'add_route', done: false }],
    };
    renderAt('/');
    expect(await screen.findByRole('heading', { name: 'Finish setting up' })).toBeVisible();
    expect(cards()).toBeVisible();
  });
});
