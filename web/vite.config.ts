import tailwindcss from '@tailwindcss/vite';
import solid from 'vite-plugin-solid';
import {defineConfig} from 'vite';

// Relative base: the same build serves at `/` (live) and `/demo/` (public site).
export default defineConfig({
  root: 'web',
  base: './',
  plugins: [solid(), tailwindcss()],
  build: {outDir: 'dist', emptyOutDir: true, target: 'es2022', assetsInlineLimit: 0},
  server: {proxy: {'/api': 'http://127.0.0.1:8813'}}
});
