// editor_stats_barrier.test.mjs — 写作统计上报队列的序号账本（Issue #829 评论 #5996577737 第 2 项）。
//
// 验证：
//   1. 成功路径：flushThrough(barrier) 在 barrier 以内全部成功时返回 true。
//   2. 失败不被后来的 flush 抹掉：第 1 条失败，之后再 flushThrough(同一 barrier) 仍返回 false。
//      （这正是上一版 flushFailures 在 flush 开头清零导致的漏报。）
//   3. barrier 之后的失败不影响更早的 barrier：第 2 条失败，flushThrough(1) 仍返回 true。
//      （保存只该关心自己那份正文对应的统计。）
//   4. 丢弃是已确定缺口：dropped(seq) 不再计入脏序号，后续条目正常推进完成水位后
//      isCleanThrough 恢复 true；缺口由 takeNewGap() 作为一次有界事实上报（Issue #1069 复审 P2）。
//   5. 完成序号单调推进，失败也推进 —— 否则 flushThrough 会等一条永远等不到的 barrier。
//      完成序号是单调的（串行 drain 保证按序处理），所以越早的 barrier 一定被更晚的覆盖。
//   6. 反例：seq2 失败、seq5 又失败，isCleanThrough(4) 必须是 false
//      （#5997254152 第 1 项：用「最大失败序号」判会把更早的失败洗掉）。
//   7. 丢弃不再否决更晚的 barrier：seq5 丢弃不影响完成水位，但 seq2 仍失败时
//      isCleanThrough(2) / (5) 都仍是 false（失败仍按最早序号记账）。
//
// 运行：node --experimental-strip-types editor_stats_barrier.test.mjs

import { strict as assert } from 'node:assert'
import { StatsBarrierLedger } from '../editor_stats_barrier.ts'

let passed = 0
const test = (name, fn) => {
  fn()
  passed++
  console.log(`  [PASS] ${name}`)
}

console.log('editor_stats_barrier 序号账本测试（Issue #829 评论 #5996577737 第 2 项）')
console.log('---')

test('成功路径：flushThrough(barrier) 返回 true', () => {
  const l = new StatsBarrierLedger()
  const s1 = l.nextSeq()
  const s2 = l.nextSeq()
  l.complete(s1, true)
  l.complete(s2, true)
  assert.equal(l.currentSeq(), 2)
  assert.equal(l.isCompleteThrough(2), true)
  assert.equal(l.isCleanThrough(2), true)
})

test('失败不被后来的 flush 抹掉（上一版 flushFailures 清零导致的漏报）', () => {
  const l = new StatsBarrierLedger()
  const s1 = l.nextSeq()
  l.complete(s1, false)
  // 第一次调用看到失败
  assert.equal(l.isCleanThrough(s1), false)
  // 之后「又 flush 了一次」，失败不能被抹掉
  assert.equal(l.isCleanThrough(s1), false)
})

test('barrier 之后的失败不影响更早的 barrier', () => {
  const l = new StatsBarrierLedger()
  const s1 = l.nextSeq()
  const s2 = l.nextSeq()
  l.complete(s1, true)
  l.complete(s2, false)
  // 第 1 条干净：保存第 1 条正文时不该看到第 2 条的失败
  assert.equal(l.isCleanThrough(s1), true)
  // 第 2 条不干净
  assert.equal(l.isCleanThrough(s2), false)
})

test('丢弃是已完成缺口，不阻塞后续 barrier，并只上报一次', () => {
  const l = new StatsBarrierLedger()
  const s1 = l.nextSeq()
  const s2 = l.nextSeq()
  const s3 = l.nextSeq()
  l.complete(s1, true)
  l.dropped(s2)
  // 已完成序号不会被丢弃直接跳过；FIFO 保证 s3 排在 s2 之后处理并推进水位。
  assert.equal(l.isCompleteThrough(s1), true)
  assert.equal(l.isCleanThrough(s1), true)
  l.complete(s3, true)
  assert.equal(l.isCompleteThrough(s3), true)
  // 丢弃不再让后续 barrier 永久不干净（否则一次溢出会永久 STATS_WRITE_PENDING）。
  assert.equal(l.isCleanThrough(s3), true)
  const gap = l.takeNewGap()
  assert.notEqual(gap, null)
  assert.equal(gap.count, 1)
  assert.equal(gap.firstSeq, s2)
  assert.equal(gap.lastSeq, s2)
  // 同一批缺口只上报一次，之后的查询不再重复报告。
  assert.equal(l.takeNewGap(), null)
})

test('完成序号单调推进，失败也推进', () => {
  const l = new StatsBarrierLedger()
  const s1 = l.nextSeq()
  const s2 = l.nextSeq()
  // 还没处理任何一条
  assert.equal(l.isCompleteThrough(s2), false)
  l.complete(s1, true)
  // 只处理到第 1 条，第 2 条 barrier 还没到
  assert.equal(l.isCompleteThrough(s2), false)
  // 失败的第 2 条也算处理完：flushThrough 不会死等一条永远等不到的 barrier
  l.complete(s2, false)
  assert.equal(l.isCompleteThrough(s2), true)
  // 完成序号单调：越早的 barrier 一定被覆盖
  assert.equal(l.isCompleteThrough(s1), true)
  // 但干净与否分开判：第 2 条失败，第 1 条仍然干净
  assert.equal(l.isCleanThrough(s1), true)
  assert.equal(l.isCleanThrough(s2), false)
})

test('反例：更晚的失败不能洗掉更早的失败（#5997254152 第 1 项）', () => {
  const l = new StatsBarrierLedger()
  // 依次拿到 seq=1..5
  const seqs = []
  for (let i = 0; i < 5; i++) {
    seqs.push(l.nextSeq())
  }
  assert.deepEqual(seqs, [1, 2, 3, 4, 5])
  // seq=2 失败；后来 seq=5 又失败
  l.complete(seqs[1], false)
  l.complete(seqs[4], false)
  // 问的是「1..=4 里有没有缺失」：seq=2 缺了一条，必须 false。
  // 若用「最大失败序号」判，lastFailedSeq=5 会因为 5 > 4 误判成 true，把 seq=2 洗掉。
  assert.equal(l.isCleanThrough(4), false, 'seq=2 失败，最晚的失败是 seq=5，barrier=4 必须不干净')
  // barrier=1 在两条失败之前，仍然干净
  assert.equal(l.isCleanThrough(1), true)
  // barrier=2 / 5 都覆盖了 seq=2 的失败
  assert.equal(l.isCleanThrough(2), false)
  assert.equal(l.isCleanThrough(5), false)
})

test('丢弃不再否决更晚 barrier；失败仍按最早序号记账', () => {
  const l = new StatsBarrierLedger()
  const s1 = l.nextSeq()
  const s2 = l.nextSeq()
  const s5 = l.nextSeq()
  l.complete(s1, true)
  l.complete(s2, false)
  l.dropped(s5)
  assert.equal(l.isCleanThrough(2), false, 'seq=2 仍失败，barrier=2 必须不干净')
  assert.equal(l.isCleanThrough(1), true)
  // seq=5 的丢弃本身不再造成脏序号；这里仍不干净是因为 seq=2 的失败在范围内。
  assert.equal(l.isCleanThrough(5), false, 'seq=2 的失败仍在 5 的范围内')
  const gap = l.takeNewGap()
  assert.notEqual(gap, null)
  assert.equal(gap.firstSeq, s5)
})

console.log('---')
console.log(`${passed} tests passed`)
