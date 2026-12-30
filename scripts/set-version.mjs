#!/usr/bin/env node
// Writes one version into Cargo.toml and Cargo.lock so the binary and release carry the same version.
//   node scripts/set-version.mjs 0.0.1-alpha.1
import { readFileSync, writeFileSync } from 'node:fs'

const [version] = process.argv.slice(2)
if (!/^\d+\.\d+\.\d+(-(alpha|beta)\.\d+)?$/.test(version ?? '')) {
  throw new Error(`Invalid version '${version}'.`)
}

const edit = (path, change) => writeFileSync(path, change(readFileSync(path, 'utf8')))
const replace = (text, pattern, value, path) => {
  if (!pattern.test(text)) throw new Error(`${path}: nothing matches ${pattern}`)
  return text.replace(pattern, value)
}

edit('Cargo.toml', (t) => replace(t, /(\[package\]\nname = "vocalize"\nversion = ")[^"]*/, `$1${version}`, 'Cargo.toml'))
edit('Cargo.lock', (t) => replace(t, /(name = "vocalize"\nversion = ")[^"]*/, `$1${version}`, 'Cargo.lock'))

console.log(`version ${version}`)
