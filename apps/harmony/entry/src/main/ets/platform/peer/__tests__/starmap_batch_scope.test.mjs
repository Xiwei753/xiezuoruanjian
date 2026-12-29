import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

function source(path, firstDeclaration) {
  const text = readFileSync(new URL(path, import.meta.url), 'utf8')
  return stripTypeScriptTypes(text.slice(text.indexOf(firstDeclaration)).replace(/^export /gm, ''))
}

const barrierSource = source('../../../feature/starmap/platform/StarMapSyncBarrier.ets',
  'const WRITE_IDLE_TIMEOUT_MS')
const sessionSource = source('../PeerSyncSession.ets', 'export const PEER_PROTOCOL_VERSION')
const mergeSource = source('../PeerStarMapMerge.ets', 'export interface PeerStarMapMergeResult')
const rulesSource = source('../PeerPathRules.ets', 'export function isPeerDocumentPath')
const body = 'projects/p/volumes/v/chapters/c/chapter.md'
const node = 'app/starmaps/a/nodes/n.json'
const graph = 'app/starmaps/a/graph.json'
const other = 'app/starmaps/b/graph.json'
const index = 'app/starmaps/index.json'
const tomb = 'app/starmaps/b/nodes/deleted.json'

const object = (path, contentHash, deleted = false, modifiedAtMs = 10) =>
  ({ path, contentHash, deleted, modifiedAtMs, deviceId: 'remote' })

function fixture(local, remote, conflicts = []) {
  const reads = [], closes = [], updates = [], agreements = [], stages = []
  const events = [], commits = []
  const closeBridge = { closeStarMapStore: async id => {
    closes.push(id)
    return { success: true }
  } }
  const writingRegistry = {
    getInstance: () => ({
      withSyncBarrier: action => action({ reconcileAfterSync: async () => true })
    })
  }
  const make = new Function('getBridge', 'PeerSyncTransport', 'ActiveWritingSessionRegistry',
    mergeSource + '\n' + rulesSource + '\n' + barrierSource + '\n' + sessionSource +
    '\nreturn { PeerSyncSession, StarMapSyncBarrier }')
  const { PeerSyncSession, StarMapSyncBarrier } =
    make(() => closeBridge, class { close() {} }, writingRegistry)
  const barrier = StarMapSyncBarrier.getInstance()
  barrier.register({
    beforePeerCommit: async paths => events.push(['before', paths]),
    afterPeerCommit: async paths => updates.push(paths)
  })
  const core = {
    listLocalObjects: async () => local,
    stagedPaths: () => stages.map(o => o.path),
    stageRemoteObject(path, _bytes, hash, mtime, deleted, deviceId) {
      stages.push({ path, contentHash: hash, modifiedAtMs: mtime, deleted, deviceId })
      return { success: true }
    },
    async commitRemoteObjects() {
      const pending = stages.splice(0)
      const appliedObjects = pending.filter(o => !conflicts.includes(o.path))
      commits.push(...pending.map(o => [o.path, barrier.barrierHeld]))
      return { success: true, applied: appliedObjects.length,
        conflicts: pending.length - appliedObjects.length, message: 'ok', appliedObjects }
    },
    confirmPeerObjects(_id, values) { agreements.push(...values) }
  }
  const session = new PeerSyncSession('remote', 1, 'local', 'network',
    {}, {}, core, { onStatus: status => events.push(['status', status.state]) })
  session.remoteObjects = new Map(remote.map(o => [o.path, o]))
  session.localManifestSent = true
  session.remoteManifestReceived = true
  session.requestObjectAndWait = async (path, hash) => {
    reads.push([path, barrier.barrierHeld])
    const incoming = session.remoteObjects.get(path)
    core.stageRemoteObject(path, new Uint8Array(), hash, incoming.modifiedAtMs, false, 'remote')
    const receipt = await session.commitStagedObjects()
    return receipt.success && session.confirmCommitted(receipt, hash)
  }
  return { session, reads, closes, updates, agreements, events, commits }
}

test('正文变化但星图和墓碑相同：不获取闸门、不关闭缓存、不重载', async () => {
  const same = [object(graph, 'a'), object(other, 'b'), object(index, 'i'), object(tomb, 't', true)]
  const f = fixture([object(body, 'old'), ...same], [object(body, 'new'), ...same])
  await f.session.requestMissingObjects()
  assert.deepEqual(f.reads, [[body, false]])
  assert.deepEqual(f.closes, [])
  assert.deepEqual(f.updates, [])
  assert.equal(f.events.some(e => e[0] === 'before'), false)
  assert.deepEqual(f.agreements.filter(o => o.path !== body).map(o => [o.path, o.deleted]).sort(),
    same.map(o => [o.path, o.deleted]).sort())
  assert.deepEqual(f.events.at(-1), ['status', 'ready'])
})

test('混合同步：正文先提交，实际星图差异按节点、GraphMeta、索引顺序持有闸门', async () => {
  const f = fixture([object(body, 'old'), object(other, 'same')],
    [object(index, 'i'), object(graph, 'g'), object(other, 'same'), object(node, 'n'),
      object(body, 'new')])
  await f.session.requestMissingObjects()
  assert.deepEqual(f.reads, [[body, false], [node, true], [graph, true], [index, true]])
  assert.deepEqual(f.commits, f.reads)
  assert.deepEqual(f.closes, ['a', 'a'])
  assert.deepEqual(f.events.filter(e => e[0] === 'before'), [['before', [node, graph, index]]])
  assert.deepEqual(f.updates, [[node, graph, index]])
})

test('正文落盘、星图冲突：不能用正文的成功回执触发星图重载', async () => {
  const f = fixture([object(body, 'old'), object(graph, 'local')],
    [object(body, 'new'), object(graph, 'remote')], [graph])
  await f.session.requestMissingObjects()
  assert.deepEqual(f.closes, ['a'])
  assert.deepEqual(f.updates, [])
})

test('星图删除仍在闸门内提交，未变化墓碑只确认共同基线', async () => {
  const f = fixture([object(node, 'live', false, 100), object(tomb, 'same', true)],
    [object(node, 'deleted', true, 1), object(tomb, 'same', true)])
  await f.session.requestMissingObjects()
  assert.deepEqual(f.reads, [])
  assert.deepEqual(f.commits, [[node, true]])
  assert.deepEqual(f.updates, [[node]])
  assert.ok(f.agreements.some(o => o.path === tomb && o.deleted))
})
