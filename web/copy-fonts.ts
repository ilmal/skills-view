// Copy the self-hosted JetBrains Mono subsets into web/dist/fonts.
import {copyFileSync, mkdirSync} from 'node:fs';

const src = 'node_modules/@fontsource/jetbrains-mono/files';
mkdirSync('web/dist/fonts', {recursive: true});
for (const w of ['400', '500', '700']) {
  copyFileSync(`${src}/jetbrains-mono-latin-${w}-normal.woff2`, `web/dist/fonts/jbm-${w}.woff2`);
}
