import { lingui } from '@lingui/vite-plugin';
import tailwindcss from '@tailwindcss/vite';
import { tanstackRouter } from '@tanstack/router-plugin/vite';
import react from '@vitejs/plugin-react';
import { existsSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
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

/** Where the build lists the npm packages it ships, for the licence check. */
export const SHIPPED_LIST = 'node_modules/.speakmux/shipped.json';

/**
 * Lists the folder of every npm package that has a module in the built
 * page, so that `npm run licences` checks what the page ships and nothing
 * else. Only the page's own build writes it.
 */
function shippedPackages(): Plugin {
  let root = '.';
  let page = false;
  return {
    name: 'speakmux-shipped-packages',
    apply: 'build',
    configResolved(config) {
      root = config.root;
      page = resolve(config.root, config.build.outDir) === resolve(config.root, 'dist');
    },
    generateBundle(_options, bundle) {
      if (!page) return;
      const folders = new Set<string>();
      for (const file of Object.values(bundle)) {
        // Fonts come in as assets of the style sheets, not as modules.
        const ids = file.type === 'chunk' ? file.moduleIds : file.originalFileNames;
        for (const id of ids) {
          const match = /^((?:.*[\\/])?node_modules[\\/](?:@[^\\/]+[\\/])?[^\\/]+)[\\/]/.exec(id);
          if (match?.[1]) folders.add(resolve(root, match[1]));
        }
      }
      const list = resolve(root, SHIPPED_LIST);
      mkdirSync(dirname(list), { recursive: true });
      writeFileSync(list, JSON.stringify([...folders].sort(), null, 2));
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
    shippedPackages(),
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
      '/admin/api': { target: gateway, ws: true },
      '/health': gateway,
    },
  },
  test: {
    environment: 'jsdom',
    setupFiles: ['./src/test/setup.ts'],
    include: ['src/**/*.test.{ts,tsx}'],
    testTimeout: 15_000,
  },
});
