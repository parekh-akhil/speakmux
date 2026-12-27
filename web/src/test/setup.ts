import '@testing-library/jest-dom/vitest';
import { cleanup, configure } from '@testing-library/react';
import { afterEach } from 'vitest';
import '../i18n';

// A page can take over a second to show on a slow or busy computer.
configure({ asyncUtilTimeout: 5_000 });

afterEach(cleanup);
