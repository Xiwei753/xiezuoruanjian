// Run against the compiled module in the pinned AGC action checkout.
const assert = require('node:assert/strict')
const { mkdtemp, rm, writeFile } = require('node:fs/promises')
const { createServer } = require('node:http')
const { tmpdir } = require('node:os')
const { join } = require('node:path')
const { test } = require('node:test')
const { uploadWithRetry } = require(process.env.AGC_UPLOAD_MODULE)

const options = { idleMs: 100, totalMs: 1000, progressMs: 500 }
const payload = Buffer.alloc(256 * 1024, 0x61)

async function fixture(t, handle) {
  const dir = await mkdtemp(join(tmpdir(), 'agc-upload-'))
  const file = join(dir, 'test.app')
  await writeFile(file, payload)
  const server = createServer(handle)
  await new Promise((resolve, reject) => {
    server.once('error', reject)
    server.listen(0, '127.0.0.1', resolve)
  })
  t.after(async () => {
    server.closeAllConnections()
    await new Promise(resolve => server.close(resolve))
    await rm(dir, { recursive: true, force: true })
  })
  const info = id => ({
    url: `http://127.0.0.1:${server.address().port}/${id}?signature=do-not-print`,
    method: 'PUT',
    headers: { 'X-Signed-Test': 'present' },
    objectId: String(id),
  })
  return { file, info }
}

test('retries a stalled receipt with a fresh URL and returns the successful object ID', async t => {
  const seen = []
  const f = await fixture(t, async (req, res) => {
    const chunks = []
    for await (const chunk of req) chunks.push(chunk)
    seen.push([req.url, req.headers['x-signed-test'], Buffer.concat(chunks)])
    if (seen.length === 2) res.writeHead(201).end()
  })
  let attempt = 0
  const result = await uploadWithRetry(f.file, async () => f.info(++attempt), options)
  assert.equal(result.objectId, '2')
  assert.deepEqual(seen, [1, 2].map(id => [`/${id}?signature=do-not-print`, 'present', payload]))
})

test('retry stops after 3 transient HTTP failures', async t => {
  const f = await fixture(t, (req, res) => {
    req.resume()
    res.writeHead(503).end()
  })
  let attempt = 0
  await assert.rejects(uploadWithRetry(f.file, async () => f.info(++attempt), options), /HTTP 503/)
  assert.equal(attempt, 3)
})

test('a permanent rejection is reported without retry or response body', async t => {
  const f = await fixture(t, (req, res) => {
    req.resume()
    res.writeHead(403).end('private-signature')
  })
  let attempt = 0
  await assert.rejects(uploadWithRetry(f.file, async () => f.info(++attempt), options), {
    message: 'AGC upload returned HTTP 403',
  })
  assert.equal(attempt, 1)
})

test('a trickling receipt cannot bypass the wall-clock limit', async t => {
  const f = await fixture(t, (req, res) => {
    req.resume()
    res.writeHead(200)
    res.write('initial')
    const interval = setInterval(() => res.write('.'), 15)
    res.once('close', () => clearInterval(interval))
  })
  let attempt = 0
  await assert.rejects(uploadWithRetry(f.file, async () => f.info(++attempt), {
    ...options, idleMs: 500, totalMs: 250,
  }), /exceeded 0.25s \(reading receipt\)/)
  assert.equal(attempt, 3)
})
