#!/usr/bin/env node
// Fails when this checkout breaks a reference in the carve 0.1 assertion ledger
// (markup-carve/carve resources/compat/01-assertions/*.json): a ref of the form
// <engine>:<path>[::name|#anchor] whose file is missing or no longer contains the
// name or anchor. The resolution rules mirror carve's scripts/compat-01.mjs, which
// turns carve main red on the same break.
//
//   node scripts/check-ledger-refs.mjs --engine <carve-js|carve-php|carve-rs>
//        [--root <checkout>] [--ledger-dir <dir>] [--ref <carve git ref>]
import { existsSync, readFileSync, readdirSync } from 'node:fs'
import { join, resolve } from 'node:path'

const LEDGERS = ['carve-js', 'carve-php', 'carve-rs']
const TARGET = /^([\w.-]+):([^:#]+)(?:::(.+)|#(.+))?$/

function parseArgs(argv) {
  const opts = { engine: null, root: process.cwd(), ledgerDir: null, ref: 'main' }
  for (let i = 0; i < argv.length; i++) {
    const [key, value] = [argv[i], argv[i + 1]]
    if (key === '--engine') opts.engine = value
    else if (key === '--root') opts.root = value
    else if (key === '--ledger-dir') opts.ledgerDir = value
    else if (key === '--ref') opts.ref = value
    else throw new Error(`unknown argument ${key}`)
    i++
  }
  if (!LEDGERS.includes(opts.engine)) throw new Error(`--engine must be one of ${LEDGERS.join(', ')}`)
  opts.root = resolve(opts.root)
  return opts
}

async function loadLedgers({ ledgerDir, ref }) {
  if (ledgerDir) {
    return readdirSync(ledgerDir)
      .filter((f) => f.endsWith('.json'))
      .map((f) => ({ name: f, data: JSON.parse(readFileSync(join(ledgerDir, f), 'utf8')) }))
  }
  return Promise.all(
    LEDGERS.map(async (engine) => {
      const url = `https://raw.githubusercontent.com/markup-carve/carve/${ref}/resources/compat/01-assertions/${engine}.json`
      const res = await fetch(url, { signal: AbortSignal.timeout(20000) })
      if (!res.ok) throw new Error(`fetching ${url}: HTTP ${res.status}`)
      return { name: `${engine}.json`, data: await res.json() }
    }),
  )
}

function makeReader(root) {
  const cache = new Map()
  return (path) => {
    if (!cache.has(path)) {
      const file = join(root, path)
      cache.set(path, existsSync(file) ? readFileSync(file, 'utf8') : null)
    }
    return cache.get(path)
  }
}

function checkRef(ref, read) {
  const [, , path, name, anchor] = TARGET.exec(ref)
  const text = read(path)
  if (text === null) return `${path} does not exist`
  if (name && !text.includes(name)) return `${path} has no ${name}`
  if (anchor) {
    const found = /^U-\d+$/.test(anchor) ? new RegExp(`^\\| ${anchor} \\|`, 'm').test(text) : text.includes(anchor)
    if (!found) return `${path} has no ${anchor}`
  }
  return null
}

async function main() {
  const opts = parseArgs(process.argv.slice(2))
  const read = makeReader(opts.root)
  const ledgers = await loadLedgers(opts)
  let checked = 0
  const broken = []
  for (const { name, data } of ledgers) {
    for (const row of data.rows ?? []) {
      if (row.status === 'open' || typeof row.ref !== 'string') continue
      const m = TARGET.exec(row.ref)
      if (!m || m[1] !== opts.engine) continue
      checked++
      const error = checkRef(row.ref, read)
      if (error) broken.push({ name, row, error })
    }
  }
  for (const { name, row, error } of broken) {
    console.error(`::error::${error}: carve resources/compat/01-assertions/${name} row "${row.file}" / "${row.test}" (${row.status}) references ${row.ref}`)
  }
  if (broken.length) {
    console.error(
      `\n${broken.length} carve 0.1 ledger reference(s) broken. If the rename or removal is intended, update each row in` +
        ` markup-carve/carve resources/compat/01-assertions/ in a companion PR (point the ref at the new test or guide` +
        ` line), and merge it together with this one; otherwise carve main turns red.`,
    )
    process.exit(1)
  }
  console.log(`ledger refs ok: ${checked} ${opts.engine} reference(s) resolve`)
}

main().catch((err) => {
  console.error(err.message)
  process.exit(2)
})
