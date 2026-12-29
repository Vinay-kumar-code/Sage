#!/usr/bin/env node
/**
 * Syncs or increments the SAGE version across:
 *   - VERSION
 *   - Cargo.toml ([workspace.package].version)
 *   - apps/sage-desktop/tauri.conf.json (version)
 *   - ui/package.json and the npm and Cargo lockfiles
 *
 * Usage:
 *   node scripts/bump-version.mjs 0.2.0
 *   node scripts/bump-version.mjs patch|minor|major
 */
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const arg = process.argv[2];

if (!arg) {
  console.error('Usage: node scripts/bump-version.mjs <X.Y.Z|patch|minor|major>');
  process.exit(1);
}

const versionFile = path.join(root, 'VERSION');
const current = fs.readFileSync(versionFile, 'utf8').trim();

function parseSemver(v) {
  const m = v.replace(/^v/, '').match(/^(\d+)\.(\d+)\.(\d+)(?:[-+][0-9A-Za-z.-]+)?$/);
  if (!m) throw new Error(`Invalid semver version: ${v}`);
  return { major: Number(m[1]), minor: Number(m[2]), patch: Number(m[3]) };
}

let next;
if (arg === 'patch' || arg === 'minor' || arg === 'major') {
  const p = parseSemver(current);
  if (arg === 'major') next = `${p.major + 1}.0.0`;
  else if (arg === 'minor') next = `${p.major}.${p.minor + 1}.0`;
  else next = `${p.major}.${p.minor}.${p.patch + 1}`;
} else {
  const clean = arg.replace(/^v/, '');
  parseSemver(clean);
  next = clean;
}

fs.writeFileSync(versionFile, `${next}\n`);

// Update workspace.package version in root Cargo.toml
const cargoPath = path.join(root, 'Cargo.toml');
let cargo = fs.readFileSync(cargoPath, 'utf8');
const cargoUpdated = cargo.replace(
  /(\[workspace\.package\][\s\S]*?^version\s*=\s*")[^"]+(")/m,
  `$1${next}$2`
);
if (cargoUpdated === cargo && !cargo.includes(`version = "${next}"`)) {
  throw new Error('Could not update [workspace.package].version in Cargo.toml');
}
fs.writeFileSync(cargoPath, cargoUpdated);

// Update tauri.conf.json
const tauriPath = path.join(root, 'apps', 'sage-desktop', 'tauri.conf.json');
const tauri = JSON.parse(fs.readFileSync(tauriPath, 'utf8'));
tauri.version = next;
fs.writeFileSync(tauriPath, `${JSON.stringify(tauri, null, 2)}\n`);

// Update ui/package.json
const pkgPath = path.join(root, 'ui', 'package.json');
const pkg = JSON.parse(fs.readFileSync(pkgPath, 'utf8'));
pkg.version = next;
fs.writeFileSync(pkgPath, `${JSON.stringify(pkg, null, 2)}\n`);

const npmLockPath = path.join(root, 'ui', 'package-lock.json');
const npmLock = JSON.parse(fs.readFileSync(npmLockPath, 'utf8'));
npmLock.version = npmLock.packages[''].version = next;
fs.writeFileSync(npmLockPath, JSON.stringify(npmLock, null, 2) + '\n');

const lockPath = path.join(root, 'Cargo.lock');
const lock = fs.readFileSync(lockPath, 'utf8');
fs.writeFileSync(lockPath, lock.replace(
  /^(name = "sage-[^"]+"\r?\nversion = ")[^"]+(")/gm,
  (_, prefix, suffix) => prefix + next + suffix
));

console.log(`Updated SAGE version: ${current} -> ${next}`);
