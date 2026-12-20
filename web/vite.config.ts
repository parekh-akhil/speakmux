import { lingui } from '@lingui/vite-plugin';
import tailwindcss from '@tailwindcss/vite';
import { tanstackRouter } from '@tanstack/router-plugin/vite';
import react from '@vitejs/plugin-react';
import { existsSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { brotliCompressSync, constants } from 'node:zlib';
import type { Plugin } from 'vite';
import { defineConfig } from 'vitest/config';

/**
 * Writes a Brotli copy next to each text file of the build, when it is
 * smaller. The gateway embeds both and sends the copy to browsers that take
 * Brotli, so nothing is compressed while the page is served.
 */
function brotliCopies(): Plugin {
  const compressible = /\.(?:js|mjs|css|html|svg|json|webmanifest|txt)$/;
  const walk = (dir: string): string[] =>
    readdirSync(dir).flatMap((name) => {
      const path = join(dir, name);
      return statSync(path).isDirectory() ? walk(path) : [path];
    });
  // The folder this build writes to: `dist` for the page, another one when
  // Storybook builds with this configuration.
  let outDir = 'dist';
  return {
    name: 'speakmux-brotli-copies',
    apply: 'build',
    configResolved(config) {
      outDir = resolve(config.root, config.build.outDir);
    },
    closeBundle() {
      if (!existsSync(outDir)) return;
      for (const path of walk(outDir)) {
        if (!compressible.test(path)) continue;
        const bytes = readFileSync(path);
        const copy = brotliCompressSync(bytes, {
          params: { [constants.BROTLI_PARAM_QUALITY]: constants.BROTLI_MAX_QUALITY },
        });
        if (copy.length < bytes.length) writeFileSync(`${path}.br`, copy);
      }
    },
  };
}

/** The gateway the development server sends API requests to. */
const gateway = process.env.SPEAKMUX_URL ?? 'http://127.0.0.1:8080';

export default defineConfig({
  plugins: [
    tanstackRouter({
      target: 'react',
      autoCodeSplitting: true,
      routesDirectory: './src/pages',
      generatedRouteTree: './src/routeTree.gen.ts',
    }),
    react(),
    lingui({ macroTransform: true }),
    tailwindcss(),
    brotliCopies(),
  ],
  build: {
    // Files are served by the gateway, which embeds this folder.
    outDir: 'dist',
    assetsInlineLimit: 0,
    sourcemap: false,
  },
  server: {
    proxy: {
      '/v1': gateway,
      '/health': gateway,
    },
  },
  test: {
    environment: 'jsdom',
    setupFiles: ['./src/test/setup.ts'],
    include: ['src/**/*.test.{ts,tsx}'],
  },
});
