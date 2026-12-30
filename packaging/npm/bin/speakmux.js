#!/usr/bin/env node
import { spawn } from 'node:child_process';
import { constants } from 'node:os';
import { program } from '../lib/program.js';

try {
  const child = spawn(await program(), process.argv.slice(2), { stdio: 'inherit' });
  // A terminal sends Ctrl+C to both. This one waits, so that the program can end in its own way.
  process.on('SIGINT', () => {});
  for (const signal of ['SIGTERM', 'SIGHUP']) process.on(signal, () => child.kill(signal));
  child.on('error', (error) => {
    console.error(`speakmux could not be started: ${error.message}`);
    process.exit(1);
  });
  child.on('exit', (code, signal) => process.exit(code ?? 128 + (constants.signals[signal] ?? 0)));
} catch (error) {
  console.error(`speakmux was not installed: ${error.message}\nOther ways to install it: https://speakmux.com/docs/install`);
  process.exit(1);
}
