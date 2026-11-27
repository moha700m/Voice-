#!/usr/bin/env node
// Verifies that every third-party dependency (Rust crates and npm runtime packages) uses a license
// from the allow-list, and optionally writes THIRD_PARTY_NOTICES.md (`--write`).
//
// Usage: node scripts/check-licenses.mjs [--write]

import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync, existsSync } from 'node:fs';
import { join } from 'node:path';

const ALLOWED = new Set([
  'MIT', 'MIT-0', 'Apache-2.0', 'BSD-2-Clause', 'BSD-3-Clause', 'ISC', 'Zlib', '0BSD', 'BSL-1.0',
  'Unicode-3.0', 'Unicode-DFS-2016', 'CC0-1.0', 'Unlicense', 'MPL-2.0', 'OFL-1.1', 'CDLA-Permissive-2.0',
  'NCSA',
]);

function allowed(expr) {
  if (!expr) return false;
  const clean = expr.replace(/[()]/g, ' ').replace(/\s+/g, ' ').trim();
  // AND binds tighter in practice for the expressions used by crates: every AND part must pass.
  return clean.split(/ AND /i).every((part) =>
    part.split(/ OR |\//i).some((alt) => ALLOWED.has(alt.replace(/ WITH .*/i, '').trim())),
  );
}

const root = new URL('..', import.meta.url).pathname;
const problems = [];
const rows = [];

// ---- Rust
const meta = JSON.parse(
  execFileSync('cargo', ['metadata', '--format-version', '1', '--locked'], { cwd: root, maxBuffer: 1 << 28 }).toString(),
);
const members = new Set(meta.workspace_members);
// Only packages reachable on the target we ship: resolve from the dependency graph.
const resolved = new Set(meta.resolve.nodes.map((n) => n.id));
for (const p of meta.packages) {
  if (members.has(p.id) || !resolved.has(p.id)) continue;
  const lic = p.license ?? (p.license_file ? `file:${p.license_file}` : null);
  rows.push({ eco: 'cargo', name: p.name, version: p.version, license: lic ?? 'UNKNOWN' });
  if (!allowed(p.license)) problems.push(`cargo ${p.name}@${p.version}: ${lic ?? 'no license field'}`);
}

// ---- npm (production dependencies only)
const pkg = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'));
const seen = new Set();
function walk(name) {
  if (seen.has(name)) return;
  seen.add(name);
  const dir = join(root, 'node_modules', name);
  if (!existsSync(join(dir, 'package.json'))) return;
  const pj = JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8'));
  const lic = typeof pj.license === 'string' ? pj.license : pj.license?.type;
  rows.push({ eco: 'npm', name, version: pj.version, license: lic ?? 'UNKNOWN' });
  if (!allowed(lic)) problems.push(`npm ${name}@${pj.version}: ${lic ?? 'no license field'}`);
  for (const dep of Object.keys(pj.dependencies ?? {})) walk(dep);
}
for (const dep of Object.keys(pkg.dependencies ?? {})) walk(dep);

rows.sort((a, b) => a.eco.localeCompare(b.eco) || a.name.localeCompare(b.name));
const counts = rows.reduce((m, r) => ((m[r.license] = (m[r.license] ?? 0) + 1), m), {});
console.log(`Checked ${rows.length} third-party packages.`);
for (const [l, n] of Object.entries(counts).sort((a, b) => b[1] - a[1])) console.log(`  ${String(n).padStart(4)}  ${l}`);

if (process.argv.includes('--write')) {
  const lines = [
    '# Third-party notices',
    '',
    'Voice Studio is built on the open-source packages listed below. Each package is distributed under',
    'its own license (shown here as the SPDX expression declared by the package). Full license texts are',
    'included in each package\'s source distribution (crates.io / npm).',
    '',
    'Notable components:',
    '',
    '- **nnnoiseless** (BSD-3-Clause) — Rust port of Xiph.Org\'s RNNoise neural noise suppression.',
    '- **cpal** (Apache-2.0) — audio I/O (WASAPI on Windows).',
    '- **Symphonia** (MPL-2.0) — audio decoding for the soundboard. Used unmodified as a library.',
    '- **RustFFT / realfft** (MIT OR Apache-2.0) — FFTs for the pitch/formant engine and Wiener filter.',
    '- **Tauri** (MIT OR Apache-2.0), **React** (MIT), **Tailwind CSS** (MIT), **lucide** icons (ISC).',
    '- **Inter** and **IBM Plex Sans Arabic** fonts (SIL Open Font License 1.1).',
    '- Reverb topology based on *Freeverb* by Jezar at Dreampoint (public domain).',
    '',
    '**VB-CABLE** (VB-Audio Software) is *not* bundled. It is a separate driver the user installs from',
    'https://vb-audio.com/Cable/ under VB-Audio\'s own license (donationware).',
    '',
    '| Ecosystem | Package | Version | License |',
    '|---|---|---|---|',
    ...rows.map((r) => `| ${r.eco} | ${r.name} | ${r.version} | ${r.license} |`),
    '',
  ];
  writeFileSync(join(root, 'THIRD_PARTY_NOTICES.md'), lines.join('\n'));
  console.log('Wrote THIRD_PARTY_NOTICES.md');
}

if (problems.length) {
  console.error(`\n${problems.length} package(s) need review:`);
  for (const p of problems) console.error(`  - ${p}`);
  process.exit(1);
}
console.log('All licenses are on the allow-list.');
