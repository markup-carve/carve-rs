// Retries of check-ledger-refs.mjs against a local server: node --test scripts/check-ledger-refs.test.mjs
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { fileURLToPath } from 'node:url'
import { describe, test } from 'node:test'

const SCRIPT = fileURLToPath(new URL('./check-ledger-refs.mjs', import.meta.url))

/** Runs the check with pauses of 1 ms; `answer(response, n)` handles the nth request for each ledger. */
async function check(answer, args = []) {
  const requests = new Map()
  const server = createServer((request, response) => {
    const n = (requests.get(request.url) ?? 0) + 1
    requests.set(request.url, n)
    answer(response, n)
  })
  await new Promise((done) => server.listen(0, '127.0.0.1', done))
  const base = `http://127.0.0.1:${server.address().port}`
  const child = spawn(process.execPath, [SCRIPT, '--engine', 'carve-js', '--base-url', base, '--pauses', '1,1,1,1', ...args])
  let stderr = ''
  child.stderr.on('data', (chunk) => { stderr += chunk })
  child.stdout.resume()
  const status = await new Promise((done) => child.on('close', done))
  server.closeAllConnections()
  server.close()
  return { status, stderr, requests: [...requests.values()] }
}

const status = (code) => (response) => response.writeHead(code).end()
const ledger = (response) => response.end('{"rows":[]}')

describe('ledger downloads', { concurrency: true }, () => {
  for (const [name, fail] of [['503', status(503)], ['429', status(429)], ['lost connection', (response) => response.destroy()]]) {
    test(`a ${name} four times, then the ledger`, async () => {
      const run = await check((response, n) => (n < 5 ? fail(response) : ledger(response)))
      assert.deepEqual([run.status, run.requests], [0, [5, 5, 5]], run.stderr)
    })
  }

  test('a timeout, then the ledger', async () => {
    const run = await check((response, n) => { if (n > 1) ledger(response) }, ['--timeout', '1000'])
    assert.deepEqual([run.status, run.requests], [0, [2, 2, 2]], run.stderr)
  })

  test('a 503 five times fails', async () => {
    const run = await check(status(503))
    assert.equal(run.status, 2)
    assert.match(run.stderr, /HTTP 503$/m)
    assert.ok(Math.max(...run.requests) === 5, run.stderr)
  })

  test('the default pauses are 2, 5, 15 and 30 s', () => {
    assert.match(readFileSync(SCRIPT, 'utf8'), /RETRY_PAUSES = \[2000, 5000, 15000, 30000\]/)
  })

  test('a 404 fails at once', async () => {
    const run = await check(status(404))
    assert.equal(run.status, 2)
    assert.match(run.stderr, /HTTP 404$/m)
    assert.ok(run.requests.every((n) => n === 1), run.stderr)
  })
})
