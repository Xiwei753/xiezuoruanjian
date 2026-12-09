import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const source = readFileSync(new URL('../NetworkStatusService.ets', import.meta.url), 'utf8')
const script = stripTypeScriptTypes(source.slice(source.indexOf('const TAG =')).replace(/\bexport /g, ''))
const makeService = new Function('connection', script + '\nreturn NetworkStatusService.getInstance()')

test('network diagnostics reports proxy presence without exporting its settings', async () => {
  const service = makeService({
    async getDefaultHttpProxy() {
      return { host: 'private-proxy.example', port: 8080, exclusionList: ['private-repo.example'] }
    }
  })
  assert.equal(await service.queryDefaultHttpProxyState(), 'configured')
})

test('an absent proxy and a failed system query are distinct', async () => {
  const absent = makeService({ async getDefaultHttpProxy() { return { host: '', port: 0 } } })
  const unknown = makeService({ async getDefaultHttpProxy() { throw new Error('private settings') } })
  assert.equal(await absent.queryDefaultHttpProxyState(), 'not_configured')
  assert.equal(await unknown.queryDefaultHttpProxyState(), 'unknown')
})
