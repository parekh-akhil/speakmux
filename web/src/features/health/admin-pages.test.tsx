import { screen, within } from '@testing-library/react';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { admin, gateway, resetAdmin } from '../../test/gateway';
import { renderAt } from '../../test/render';

beforeAll(() => gateway.listen({ onUnhandledFrame: 'error' }));
afterEach(() => {
  gateway.resetHandlers();
  resetAdmin();
});
afterAll(() => gateway.close());

describe('Services', () => {
  it('shows each service with its keys by name and its models', async () => {
    renderAt('/services');
    const card = await screen.findByRole('region', { name: 'Groq' });
    expect(within(card).getByText('GROQ_API_KEY')).toBeVisible();
    expect(within(card).getByText('groq/whisper-large-v3-turbo')).toBeVisible();
    expect(within(card).getByRole('heading', { name: 'Speaks with' })).toBeVisible();
  });

  it('shows how to add one when there are none', async () => {
    admin.services = [];
    renderAt('/services');
    await screen.findByText('No services yet');
    expect(
      await screen.findByText('Add one with its key, and the gateway can call it at once.'),
    ).toBeVisible();
    expect(screen.getByRole('button', { name: 'Add a service' })).toBeVisible();
  });

  it('shows the lines of the file when the page cannot change settings', async () => {
    admin.services = [];
    admin.config = { ...admin.config, can_change: false };
    renderAt('/services');
    await screen.findByText('No services yet');
    expect(await screen.findByText(/\[providers\.groq\]/)).toBeVisible();
    expect(screen.queryByRole('button', { name: 'Add a service' })).toBeNull();
  });
});

describe('Routes', () => {
  it('shows each route with its steps in order', async () => {
    renderAt('/routes');
    const card = await screen.findByRole('region', { name: 'Everyday listening' });
    expect(within(card).getByText('everyday-listening')).toBeVisible();
    expect(within(card).getByText('Step 1, up to 20 seconds')).toBeVisible();
    expect(within(card).getByText('Gives up after 30 seconds in all.')).toBeVisible();
  });
});

describe('Health check', () => {
  it('says all is well when it is', async () => {
    renderAt('/health-check');
    expect(await screen.findByText('No problems found.')).toBeVisible();
    expect(await screen.findByText('Nothing to check yet.')).toBeVisible();
  });

  it('gives a plain fix for each problem, the keys not set and a changed file', async () => {
    admin.problems = {
      file: '/srv/speakmux/config.toml',
      changed: true,
      problems: [
        {
          code: 'unknown_key',
          line: 4,
          column: 1,
          message: 'unknown key `stratgy`, expected one of: strategy',
        },
      ],
      warnings: [
        {
          code: 'unlisted_model',
          route: 'everyday-listening',
          message: 'groq does not list whisper-large-v4',
        },
      ],
      unset: ['GROQ_API_KEY'],
    };
    renderAt('/health-check');
    const problem = await screen.findByRole('alert');
    expect(problem).toHaveTextContent('Line 4, column 1');
    expect(problem).toHaveTextContent('This setting is not one speakmux knows.');
    expect(problem).toHaveTextContent('unknown key `stratgy`');
    expect(screen.getByText('The file changed since the gateway read it')).toBeVisible();
    expect(screen.getByText('GROQ_API_KEY')).toBeVisible();
    expect(screen.getByText(/does not list this model/)).toBeVisible();
  });

  it('lists a resting service, why it rests and when it is back', async () => {
    admin.health = {
      read_at: 1_766_160_600,
      routes: [
        {
          name: 'everyday-listening',
          direct: false,
          targets: [
            {
              service: 'groq',
              model: 'whisper-large-v3-turbo',
              key: 'GROQ_API_KEY',
              state: 'resting',
              cause: 'quota',
              until: 1_766_160_900,
            },
          ],
        },
      ],
    };
    renderAt('/health-check');
    expect(await screen.findByText('The service says its limit is used up.')).toBeVisible();
    expect(screen.getByText(/Back in 5 minutes/)).toBeVisible();
    expect(screen.getByText('Resting')).toBeVisible();
  });
});

describe('Home', () => {
  it('lists the setup steps left, with a way to each', async () => {
    admin.status.checklist = [
      { id: 'add_service', done: true },
      { id: 'add_route', done: false },
      { id: 'protect_gateway', done: false },
    ];
    renderAt('/');
    const steps = await screen.findByRole('region', { name: 'Finish setting up' });
    expect(within(steps).getByText('(done)')).toBeInTheDocument();
    expect(within(steps).getByRole('link', { name: 'See how' })).toHaveAttribute('href', '/routes');
  });

  it('hides the steps once all are done, and points to Health check when needed', async () => {
    admin.problems.unset = ['GROQ_API_KEY'];
    renderAt('/');
    await screen.findByText('Something needs a look');
    expect(screen.getByRole('link', { name: 'Open Health check' })).toHaveAttribute(
      'href',
      '/health-check',
    );
    expect(screen.queryByRole('region', { name: 'Finish setting up' })).toBeNull();
  });

  it('says any key will do when the gateway takes requests without one', async () => {
    admin.status.authentication = false;
    renderAt('/');
    expect(await screen.findByText(/any API key the app asks for will do/)).toBeVisible();
  });
});
