// Bug reports from the page (the Report button): POST /api/report with a JSON body is saved as
// <time>-<words>.json, with the commit the server runs from (docs/architectures/web.md §2).
//   - `vite dev`: in reports/ at the repository root, as always.
//   - A deployed server: only when REPORTS_DIR names a directory, within a size and a rate limit.
//     Otherwise it answers 501 and the page downloads the report as a file instead.
// Nothing is sent anywhere else.
import { dev } from '$app/env';
import { error, json } from '@sveltejs/kit';
import { execSync } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import type { RequestHandler } from './$types';

export const prerender = false;

const MAX_BYTES = 4_000_000;
/** A deployed server keeps at most this many reports an hour. */
const PER_HOUR = 60;

function where(): string | null {
  if (process.env.REPORTS_DIR) return resolve(process.env.REPORTS_DIR);
  return dev ? resolve('..', 'reports') : null;
}

function commit(): string {
  if (process.env.COMMIT) return process.env.COMMIT;
  try {
    let c = execSync('git rev-parse --short HEAD').toString().trim();
    if (execSync('git status --porcelain -- ../crates ../cards ../web/src').toString().trim()) c += '+changes';
    return c;
  } catch {
    return 'unknown';
  }
}

let hour = { start: Date.now(), count: 0 };

export const POST: RequestHandler = async ({ request }) => {
  const dir = where();
  if (!dir) error(501, 'Reports are not kept on this server');
  if (Date.now() - hour.start > 3_600_000) hour = { start: Date.now(), count: 0 };
  if (!dev && ++hour.count > PER_HOUR) error(429, 'Too many reports this hour');
  const body = await request.text();
  if (body.length > MAX_BYTES) error(413, 'The report is too large');
  let report: { text?: unknown };
  try {
    report = JSON.parse(body);
  } catch (e) {
    error(400, String(e));
  }
  const words = String(report.text ?? '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .split('-')
    .filter(Boolean)
    .slice(0, 6)
    .join('-');
  const stamp = new Date().toISOString().replace(/[:.]/g, '-').slice(0, 19);
  const name = `${stamp}${words ? '-' + words : ''}.json`;
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, name), JSON.stringify({ ...report, commit: commit(), saved: new Date().toISOString() }, null, 2) + '\n');
  return json({ file: dev ? 'reports/' + name : name });
};
