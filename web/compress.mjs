// Compress the static build beside its files (the Dockerfile runs it; server.mjs serves them).
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { brotliCompressSync, constants, gzipSync } from 'node:zlib';

const DIST = join(import.meta.dirname, 'dist');
for (const f of readdirSync(DIST, { recursive: true, withFileTypes: true })) {
  if (!f.isFile() || /\.(br|gz|png)$/.test(f.name)) continue;
  const full = join(f.parentPath, f.name);
  const body = readFileSync(full);
  if (body.length < 1024) continue;
  writeFileSync(full + '.br', brotliCompressSync(body, { params: { [constants.BROTLI_PARAM_QUALITY]: 9 } }));
  writeFileSync(full + '.gz', gzipSync(body, { level: 9 }));
}
