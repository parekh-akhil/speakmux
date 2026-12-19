import { act, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { http, HttpResponse } from 'msw';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { admin, gateway, resetAdmin } from '../../test/gateway';
import { renderAt } from '../../test/render';

beforeAll(() => gateway.listen({ onUnhandledFrame: 'error' }));
afterEach(() => {
  gateway.resetHandlers();
  resetAdmin();
  window.history.replaceState(null, '', '/');
});
afterAll(() => gateway.close());

describe('Sign in', () => {
  it('sends a signed-out visitor to Sign in, then back to the page they wanted', async () => {
    admin.session = { set_up: true, signed_in: false };
    const user = userEvent.setup();
    const { router } = renderAt('/services');

    await screen.findByRole('heading', { level: 1, name: 'Sign in' });
    expect(router.state.location.search).toEqual({ redirect: '/services' });
    await user.type(screen.getByLabelText('Admin password'), 'correct horse battery');
    await act(() => user.click(screen.getByRole('button', { name: 'Sign in' })));

    await screen.findByRole('heading', { level: 1, name: 'Services' });
    expect(router.state.location.pathname).toBe('/services');
  });

  it('says so beside the field when the password is wrong', async () => {
    admin.session = { set_up: true, signed_in: false };
    const user = userEvent.setup();
    renderAt('/sign-in');

    await user.type(await screen.findByLabelText('Admin password'), 'not the one at all');
    await act(() => user.click(screen.getByRole('button', { name: 'Sign in' })));

    expect(await screen.findByText('That is not the admin password.')).toBeVisible();
    expect(screen.getByLabelText('Admin password')).toHaveAttribute('aria-invalid', 'true');
  });

  it('asks the visitor to wait after too many tries', async () => {
    admin.session = { set_up: true, signed_in: false };
    gateway.use(
      http.post('*/admin/api/sign-in', () =>
        HttpResponse.json(
          {
            error: {
              message: 'Too many tries.',
              type: 'rate_limit_error',
              param: null,
              code: 'too_many_tries',
            },
          },
          { status: 429, headers: { 'retry-after': '8' } },
        ),
      ),
    );
    const user = userEvent.setup();
    renderAt('/sign-in');
    await user.type(await screen.findByLabelText('Admin password'), 'whatever it may be');
    await act(() => user.click(screen.getByRole('button', { name: 'Sign in' })));

    expect(await screen.findByText('Wait 8 seconds, then try again.')).toBeVisible();
  });

  it('ignores a redirect to another site', async () => {
    admin.session = { set_up: true, signed_in: false };
    const { router } = renderAt('/sign-in?redirect=%2F%2Fexample.com');
    await screen.findByRole('heading', { level: 1, name: 'Sign in' });
    expect(router.state.location.search).toEqual({});
  });

  it('signs out and goes back to Sign in', async () => {
    const user = userEvent.setup();
    renderAt('/');
    await screen.findByRole('heading', { level: 1 });
    const [signOut] = screen.getAllByRole('button', { name: 'Sign out' });
    await act(() => user.click(signOut!));
    await screen.findByRole('heading', { level: 1, name: 'Sign in' });
  });
});

describe('Set up', () => {
  it('sends a gateway that has no password yet to Set up', async () => {
    admin.session = { set_up: false, signed_in: false };
    renderAt('/');
    await screen.findByRole('heading', { level: 1, name: 'Open the setup link' });
    expect(screen.getByText('speakmux serve')).toBeVisible();
  });

  it('takes the code from the link, hides it, and saves the password', async () => {
    admin.session = { set_up: false, signed_in: false };
    let sent: unknown;
    gateway.use(
      http.post('*/admin/api/setup', async ({ request }) => {
        sent = await request.json();
        admin.session = { set_up: true, signed_in: true };
        return new HttpResponse(null, { status: 204 });
      }),
    );
    window.history.replaceState(null, '', '/setup#code=abc123');
    const user = userEvent.setup();
    renderAt('/setup');

    await screen.findByRole('heading', { level: 1, name: 'Choose the admin password' });
    expect(window.location.hash).toBe('');
    await user.type(screen.getByLabelText('New admin password'), 'short');
    await act(() => user.click(screen.getByRole('button', { name: 'Save and sign in' })));
    expect(await screen.findByText('Use at least 12 characters.')).toBeVisible();
    expect(sent).toBeUndefined();

    await user.clear(screen.getByLabelText('New admin password'));
    await user.type(screen.getByLabelText('New admin password'), 'a long and quiet river');
    await act(() => user.click(screen.getByRole('button', { name: 'Save and sign in' })));

    await waitFor(() =>
      expect(sent).toEqual({ code: 'abc123', password: 'a long and quiet river' }),
    );
    await screen.findByRole('heading', { level: 1, name: /Your speech gateway/ });
  });
});
