// ─── Stats Wire Decoders ───
// Issue #1077：本文件的 decoder 由 tools/bridge_codegen 从 Rust serde DTO 的
// Schemars 序列化契约生成；块外只保留 Core 契约无法表达的兼容逻辑。
// 不要手改生成块；改 Rust DTO 后运行：
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .

// <wire-generated>
// 本块由 tools/bridge_codegen 从 Rust serde DTO 的 Schemars 序列化契约生成。
// 不要手改 decoder：新增/修改字段只改 core/writer_core 的 Rust DTO，然后运行
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .
import { DecodeResult, ok, err, reqStr, optStr, reqNum, optNum, reqBool, optBool, nullStr, nullNum, nullObj, reqObj, optObj, reqArray, optArray, nullArray, reqStrArray, optStrArray, nullStrArray, reqNumArray, optNumArray, nullNumArray, decodeNumberTuple } from './WireDecodeSupport'
import { DateRange } from '../dto/ProjectDtos'
import { ContributionActorStats, ContributionCounts, ContributionDayActorStats, ContributionDayStats, ContributionDeviceStats, ContributionEntrypointStats, ContributionObjectTypeStats, ContributionSliceStats, ContributionStats, StarMapStatsRecord, StarMapStatsSummary, WritingStatsExplorer, WritingStatsHeatmap, WritingStatsHeatmapDay, WritingStatsLifetime, WritingStatsPeriodCard, WritingStatsRecord, WritingStatsRecords, WritingStatsSelectedPeriod, WritingStatsTrend, WritingStatsTrendPoint } from '../dto/StatsDtos'
import { decodeDateRange } from './ProjectWireDecoders'

export function decodeContributionActorStats(data: Object): DecodeResult<ContributionActorStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ContributionActorStats>('ContributionActorStats: expected object')
  }
  const actorR = reqStr(data, 'actor')
  if (!actorR.ok || actorR.value === undefined) { return err<ContributionActorStats>(`ContributionActorStats.actor: ${actorR.error ?? 'missing or wrong type'}`) }
  const actor: string = actorR.value
  const countsR = reqObj(data, 'counts')
  if (!countsR.ok || countsR.value === undefined) { return err<ContributionActorStats>(`ContributionActorStats.counts: ${countsR.error ?? 'missing object'}`) }
  const countsDecoded = decodeContributionCounts(countsR.value)
  if (!countsDecoded.ok || countsDecoded.value === undefined) { return err<ContributionActorStats>(`ContributionActorStats.counts: ${countsDecoded.error ?? 'decode failed'}`) }
  const counts: ContributionCounts = countsDecoded.value
  const retainedCharsR = reqNum(data, 'retainedChars')
  if (!retainedCharsR.ok || retainedCharsR.value === undefined) { return err<ContributionActorStats>(`ContributionActorStats.retainedChars: ${retainedCharsR.error ?? 'missing or wrong type'}`) }
  const retainedChars: number = retainedCharsR.value
  const value: ContributionActorStats = { actor: actor, counts: counts, retainedChars: retainedChars }
  return ok<ContributionActorStats>(value)
}

export function decodeContributionCounts(data: Object): DecodeResult<ContributionCounts> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ContributionCounts>('ContributionCounts: expected object')
  }
  const aiDirectionOperationsR = reqNum(data, 'aiDirectionOperations')
  if (!aiDirectionOperationsR.ok || aiDirectionOperationsR.value === undefined) { return err<ContributionCounts>(`ContributionCounts.aiDirectionOperations: ${aiDirectionOperationsR.error ?? 'missing or wrong type'}`) }
  const aiDirectionOperations: number = aiDirectionOperationsR.value
  const aiInputCharsR = reqNum(data, 'aiInputChars')
  if (!aiInputCharsR.ok || aiInputCharsR.value === undefined) { return err<ContributionCounts>(`ContributionCounts.aiInputChars: ${aiInputCharsR.error ?? 'missing or wrong type'}`) }
  const aiInputChars: number = aiInputCharsR.value
  const aiOutputCharsR = reqNum(data, 'aiOutputChars')
  if (!aiOutputCharsR.ok || aiOutputCharsR.value === undefined) { return err<ContributionCounts>(`ContributionCounts.aiOutputChars: ${aiOutputCharsR.error ?? 'missing or wrong type'}`) }
  const aiOutputChars: number = aiOutputCharsR.value
  const createdObjectsR = reqNum(data, 'createdObjects')
  if (!createdObjectsR.ok || createdObjectsR.value === undefined) { return err<ContributionCounts>(`ContributionCounts.createdObjects: ${createdObjectsR.error ?? 'missing or wrong type'}`) }
  const createdObjects: number = createdObjectsR.value
  const deletedCharsR = reqNum(data, 'deletedChars')
  if (!deletedCharsR.ok || deletedCharsR.value === undefined) { return err<ContributionCounts>(`ContributionCounts.deletedChars: ${deletedCharsR.error ?? 'missing or wrong type'}`) }
  const deletedChars: number = deletedCharsR.value
  const deletedObjectsR = reqNum(data, 'deletedObjects')
  if (!deletedObjectsR.ok || deletedObjectsR.value === undefined) { return err<ContributionCounts>(`ContributionCounts.deletedObjects: ${deletedObjectsR.error ?? 'missing or wrong type'}`) }
  const deletedObjects: number = deletedObjectsR.value
  const insertedCharsR = reqNum(data, 'insertedChars')
  if (!insertedCharsR.ok || insertedCharsR.value === undefined) { return err<ContributionCounts>(`ContributionCounts.insertedChars: ${insertedCharsR.error ?? 'missing or wrong type'}`) }
  const insertedChars: number = insertedCharsR.value
  const linkedObjectsR = reqNum(data, 'linkedObjects')
  if (!linkedObjectsR.ok || linkedObjectsR.value === undefined) { return err<ContributionCounts>(`ContributionCounts.linkedObjects: ${linkedObjectsR.error ?? 'missing or wrong type'}`) }
  const linkedObjects: number = linkedObjectsR.value
  const modifiedCharsR = reqNum(data, 'modifiedChars')
  if (!modifiedCharsR.ok || modifiedCharsR.value === undefined) { return err<ContributionCounts>(`ContributionCounts.modifiedChars: ${modifiedCharsR.error ?? 'missing or wrong type'}`) }
  const modifiedChars: number = modifiedCharsR.value
  const operationsR = reqNum(data, 'operations')
  if (!operationsR.ok || operationsR.value === undefined) { return err<ContributionCounts>(`ContributionCounts.operations: ${operationsR.error ?? 'missing or wrong type'}`) }
  const operations: number = operationsR.value
  const unlinkedObjectsR = reqNum(data, 'unlinkedObjects')
  if (!unlinkedObjectsR.ok || unlinkedObjectsR.value === undefined) { return err<ContributionCounts>(`ContributionCounts.unlinkedObjects: ${unlinkedObjectsR.error ?? 'missing or wrong type'}`) }
  const unlinkedObjects: number = unlinkedObjectsR.value
  const updatedObjectsR = reqNum(data, 'updatedObjects')
  if (!updatedObjectsR.ok || updatedObjectsR.value === undefined) { return err<ContributionCounts>(`ContributionCounts.updatedObjects: ${updatedObjectsR.error ?? 'missing or wrong type'}`) }
  const updatedObjects: number = updatedObjectsR.value
  const value: ContributionCounts = { aiDirectionOperations: aiDirectionOperations, aiInputChars: aiInputChars, aiOutputChars: aiOutputChars, createdObjects: createdObjects, deletedChars: deletedChars, deletedObjects: deletedObjects, insertedChars: insertedChars, linkedObjects: linkedObjects, modifiedChars: modifiedChars, operations: operations, unlinkedObjects: unlinkedObjects, updatedObjects: updatedObjects }
  return ok<ContributionCounts>(value)
}

export function decodeContributionDayActorStats(data: Object): DecodeResult<ContributionDayActorStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ContributionDayActorStats>('ContributionDayActorStats: expected object')
  }
  const actorR = reqStr(data, 'actor')
  if (!actorR.ok || actorR.value === undefined) { return err<ContributionDayActorStats>(`ContributionDayActorStats.actor: ${actorR.error ?? 'missing or wrong type'}`) }
  const actor: string = actorR.value
  const countsR = reqObj(data, 'counts')
  if (!countsR.ok || countsR.value === undefined) { return err<ContributionDayActorStats>(`ContributionDayActorStats.counts: ${countsR.error ?? 'missing object'}`) }
  const countsDecoded = decodeContributionCounts(countsR.value)
  if (!countsDecoded.ok || countsDecoded.value === undefined) { return err<ContributionDayActorStats>(`ContributionDayActorStats.counts: ${countsDecoded.error ?? 'decode failed'}`) }
  const counts: ContributionCounts = countsDecoded.value
  const dateR = reqStr(data, 'date')
  if (!dateR.ok || dateR.value === undefined) { return err<ContributionDayActorStats>(`ContributionDayActorStats.date: ${dateR.error ?? 'missing or wrong type'}`) }
  const date: string = dateR.value
  const entrypointsR = reqArray(data, 'entrypoints')
  if (!entrypointsR.ok) { return err<ContributionDayActorStats>(`ContributionDayActorStats.entrypoints: ${entrypointsR.error ?? 'invalid'}`) }
  const entrypointsSrc: Object[] = entrypointsR.value ?? []
  const entrypoints: ContributionEntrypointStats[] = []
  {
    for (let i = 0; i < entrypointsSrc.length; i++) {
      const item: Object = entrypointsSrc[i]
      const itemR = decodeContributionEntrypointStats(item)
      if (!itemR.ok || itemR.value === undefined) { return err<ContributionDayActorStats>(`ContributionDayActorStats.entrypoints: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      entrypoints.push(itemR.value)
    }
  }
  const slicesR = reqArray(data, 'slices')
  if (!slicesR.ok) { return err<ContributionDayActorStats>(`ContributionDayActorStats.slices: ${slicesR.error ?? 'invalid'}`) }
  const slicesSrc: Object[] = slicesR.value ?? []
  const slices: ContributionSliceStats[] = []
  {
    for (let i = 0; i < slicesSrc.length; i++) {
      const item: Object = slicesSrc[i]
      const itemR = decodeContributionSliceStats(item)
      if (!itemR.ok || itemR.value === undefined) { return err<ContributionDayActorStats>(`ContributionDayActorStats.slices: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      slices.push(itemR.value)
    }
  }
  const trustedOperationsR = reqNum(data, 'trustedOperations')
  if (!trustedOperationsR.ok || trustedOperationsR.value === undefined) { return err<ContributionDayActorStats>(`ContributionDayActorStats.trustedOperations: ${trustedOperationsR.error ?? 'missing or wrong type'}`) }
  const trustedOperations: number = trustedOperationsR.value
  const value: ContributionDayActorStats = { actor: actor, counts: counts, date: date, entrypoints: entrypoints, slices: slices, trustedOperations: trustedOperations }
  return ok<ContributionDayActorStats>(value)
}

export function decodeContributionDayStats(data: Object): DecodeResult<ContributionDayStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ContributionDayStats>('ContributionDayStats: expected object')
  }
  const countsR = reqObj(data, 'counts')
  if (!countsR.ok || countsR.value === undefined) { return err<ContributionDayStats>(`ContributionDayStats.counts: ${countsR.error ?? 'missing object'}`) }
  const countsDecoded = decodeContributionCounts(countsR.value)
  if (!countsDecoded.ok || countsDecoded.value === undefined) { return err<ContributionDayStats>(`ContributionDayStats.counts: ${countsDecoded.error ?? 'decode failed'}`) }
  const counts: ContributionCounts = countsDecoded.value
  const dateR = reqStr(data, 'date')
  if (!dateR.ok || dateR.value === undefined) { return err<ContributionDayStats>(`ContributionDayStats.date: ${dateR.error ?? 'missing or wrong type'}`) }
  const date: string = dateR.value
  const value: ContributionDayStats = { counts: counts, date: date }
  return ok<ContributionDayStats>(value)
}

export function decodeContributionDeviceStats(data: Object): DecodeResult<ContributionDeviceStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ContributionDeviceStats>('ContributionDeviceStats: expected object')
  }
  const countsR = reqObj(data, 'counts')
  if (!countsR.ok || countsR.value === undefined) { return err<ContributionDeviceStats>(`ContributionDeviceStats.counts: ${countsR.error ?? 'missing object'}`) }
  const countsDecoded = decodeContributionCounts(countsR.value)
  if (!countsDecoded.ok || countsDecoded.value === undefined) { return err<ContributionDeviceStats>(`ContributionDeviceStats.counts: ${countsDecoded.error ?? 'decode failed'}`) }
  const counts: ContributionCounts = countsDecoded.value
  const deviceIdR = reqStr(data, 'deviceId')
  if (!deviceIdR.ok || deviceIdR.value === undefined) { return err<ContributionDeviceStats>(`ContributionDeviceStats.deviceId: ${deviceIdR.error ?? 'missing or wrong type'}`) }
  const deviceId: string = deviceIdR.value
  const value: ContributionDeviceStats = { counts: counts, deviceId: deviceId }
  return ok<ContributionDeviceStats>(value)
}

export function decodeContributionEntrypointStats(data: Object): DecodeResult<ContributionEntrypointStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ContributionEntrypointStats>('ContributionEntrypointStats: expected object')
  }
  const entrypointR = reqStr(data, 'entrypoint')
  if (!entrypointR.ok || entrypointR.value === undefined) { return err<ContributionEntrypointStats>(`ContributionEntrypointStats.entrypoint: ${entrypointR.error ?? 'missing or wrong type'}`) }
  const entrypoint: string = entrypointR.value
  const operationsR = reqNum(data, 'operations')
  if (!operationsR.ok || operationsR.value === undefined) { return err<ContributionEntrypointStats>(`ContributionEntrypointStats.operations: ${operationsR.error ?? 'missing or wrong type'}`) }
  const operations: number = operationsR.value
  const value: ContributionEntrypointStats = { entrypoint: entrypoint, operations: operations }
  return ok<ContributionEntrypointStats>(value)
}

export function decodeContributionObjectTypeStats(data: Object): DecodeResult<ContributionObjectTypeStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ContributionObjectTypeStats>('ContributionObjectTypeStats: expected object')
  }
  const countsR = reqObj(data, 'counts')
  if (!countsR.ok || countsR.value === undefined) { return err<ContributionObjectTypeStats>(`ContributionObjectTypeStats.counts: ${countsR.error ?? 'missing object'}`) }
  const countsDecoded = decodeContributionCounts(countsR.value)
  if (!countsDecoded.ok || countsDecoded.value === undefined) { return err<ContributionObjectTypeStats>(`ContributionObjectTypeStats.counts: ${countsDecoded.error ?? 'decode failed'}`) }
  const counts: ContributionCounts = countsDecoded.value
  const objectTypeR = reqStr(data, 'objectType')
  if (!objectTypeR.ok || objectTypeR.value === undefined) { return err<ContributionObjectTypeStats>(`ContributionObjectTypeStats.objectType: ${objectTypeR.error ?? 'missing or wrong type'}`) }
  const objectType: string = objectTypeR.value
  const retainedCharsR = reqNum(data, 'retainedChars')
  if (!retainedCharsR.ok || retainedCharsR.value === undefined) { return err<ContributionObjectTypeStats>(`ContributionObjectTypeStats.retainedChars: ${retainedCharsR.error ?? 'missing or wrong type'}`) }
  const retainedChars: number = retainedCharsR.value
  const value: ContributionObjectTypeStats = { counts: counts, objectType: objectType, retainedChars: retainedChars }
  return ok<ContributionObjectTypeStats>(value)
}

export function decodeContributionSliceStats(data: Object): DecodeResult<ContributionSliceStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ContributionSliceStats>('ContributionSliceStats: expected object')
  }
  const countsR = reqObj(data, 'counts')
  if (!countsR.ok || countsR.value === undefined) { return err<ContributionSliceStats>(`ContributionSliceStats.counts: ${countsR.error ?? 'missing object'}`) }
  const countsDecoded = decodeContributionCounts(countsR.value)
  if (!countsDecoded.ok || countsDecoded.value === undefined) { return err<ContributionSliceStats>(`ContributionSliceStats.counts: ${countsDecoded.error ?? 'decode failed'}`) }
  const counts: ContributionCounts = countsDecoded.value
  const hourR = reqNum(data, 'hour')
  if (!hourR.ok || hourR.value === undefined) { return err<ContributionSliceStats>(`ContributionSliceStats.hour: ${hourR.error ?? 'missing or wrong type'}`) }
  const hour: number = hourR.value
  const value: ContributionSliceStats = { counts: counts, hour: hour }
  return ok<ContributionSliceStats>(value)
}

export function decodeContributionStats(data: Object): DecodeResult<ContributionStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ContributionStats>('ContributionStats: expected object')
  }
  const actorsR = reqArray(data, 'actors')
  if (!actorsR.ok) { return err<ContributionStats>(`ContributionStats.actors: ${actorsR.error ?? 'invalid'}`) }
  const actorsSrc: Object[] = actorsR.value ?? []
  const actors: ContributionActorStats[] = []
  {
    for (let i = 0; i < actorsSrc.length; i++) {
      const item: Object = actorsSrc[i]
      const itemR = decodeContributionActorStats(item)
      if (!itemR.ok || itemR.value === undefined) { return err<ContributionStats>(`ContributionStats.actors: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      actors.push(itemR.value)
    }
  }
  const dayActorsR = reqArray(data, 'dayActors')
  if (!dayActorsR.ok) { return err<ContributionStats>(`ContributionStats.dayActors: ${dayActorsR.error ?? 'invalid'}`) }
  const dayActorsSrc: Object[] = dayActorsR.value ?? []
  const dayActors: ContributionDayActorStats[] = []
  {
    for (let i = 0; i < dayActorsSrc.length; i++) {
      const item: Object = dayActorsSrc[i]
      const itemR = decodeContributionDayActorStats(item)
      if (!itemR.ok || itemR.value === undefined) { return err<ContributionStats>(`ContributionStats.dayActors: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      dayActors.push(itemR.value)
    }
  }
  const daysR = reqArray(data, 'days')
  if (!daysR.ok) { return err<ContributionStats>(`ContributionStats.days: ${daysR.error ?? 'invalid'}`) }
  const daysSrc: Object[] = daysR.value ?? []
  const days: ContributionDayStats[] = []
  {
    for (let i = 0; i < daysSrc.length; i++) {
      const item: Object = daysSrc[i]
      const itemR = decodeContributionDayStats(item)
      if (!itemR.ok || itemR.value === undefined) { return err<ContributionStats>(`ContributionStats.days: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      days.push(itemR.value)
    }
  }
  const devicesR = reqArray(data, 'devices')
  if (!devicesR.ok) { return err<ContributionStats>(`ContributionStats.devices: ${devicesR.error ?? 'invalid'}`) }
  const devicesSrc: Object[] = devicesR.value ?? []
  const devices: ContributionDeviceStats[] = []
  {
    for (let i = 0; i < devicesSrc.length; i++) {
      const item: Object = devicesSrc[i]
      const itemR = decodeContributionDeviceStats(item)
      if (!itemR.ok || itemR.value === undefined) { return err<ContributionStats>(`ContributionStats.devices: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      devices.push(itemR.value)
    }
  }
  const historyScopeR = reqStr(data, 'historyScope')
  if (!historyScopeR.ok || historyScopeR.value === undefined) { return err<ContributionStats>(`ContributionStats.historyScope: ${historyScopeR.error ?? 'missing or wrong type'}`) }
  const historyScope: string = historyScopeR.value
  const objectTypesR = reqArray(data, 'objectTypes')
  if (!objectTypesR.ok) { return err<ContributionStats>(`ContributionStats.objectTypes: ${objectTypesR.error ?? 'invalid'}`) }
  const objectTypesSrc: Object[] = objectTypesR.value ?? []
  const objectTypes: ContributionObjectTypeStats[] = []
  {
    for (let i = 0; i < objectTypesSrc.length; i++) {
      const item: Object = objectTypesSrc[i]
      const itemR = decodeContributionObjectTypeStats(item)
      if (!itemR.ok || itemR.value === undefined) { return err<ContributionStats>(`ContributionStats.objectTypes: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      objectTypes.push(itemR.value)
    }
  }
  const projectIdR = nullStr(data, 'projectId')
  if (!projectIdR.ok) { return err<ContributionStats>(`ContributionStats.projectId: ${projectIdR.error ?? 'invalid'}`) }
  const projectId: string | null = projectIdR.value ?? null
  const rangeR = reqObj(data, 'range')
  if (!rangeR.ok || rangeR.value === undefined) { return err<ContributionStats>(`ContributionStats.range: ${rangeR.error ?? 'missing object'}`) }
  const rangeDecoded = decodeDateRange(rangeR.value)
  if (!rangeDecoded.ok || rangeDecoded.value === undefined) { return err<ContributionStats>(`ContributionStats.range: ${rangeDecoded.error ?? 'decode failed'}`) }
  const range: DateRange = rangeDecoded.value
  const retainedTotalCharsR = reqNum(data, 'retainedTotalChars')
  if (!retainedTotalCharsR.ok || retainedTotalCharsR.value === undefined) { return err<ContributionStats>(`ContributionStats.retainedTotalChars: ${retainedTotalCharsR.error ?? 'missing or wrong type'}`) }
  const retainedTotalChars: number = retainedTotalCharsR.value
  const totalR = reqObj(data, 'total')
  if (!totalR.ok || totalR.value === undefined) { return err<ContributionStats>(`ContributionStats.total: ${totalR.error ?? 'missing object'}`) }
  const totalDecoded = decodeContributionCounts(totalR.value)
  if (!totalDecoded.ok || totalDecoded.value === undefined) { return err<ContributionStats>(`ContributionStats.total: ${totalDecoded.error ?? 'decode failed'}`) }
  const total: ContributionCounts = totalDecoded.value
  const value: ContributionStats = { actors: actors, dayActors: dayActors, days: days, devices: devices, historyScope: historyScope, objectTypes: objectTypes, projectId: projectId, range: range, retainedTotalChars: retainedTotalChars, total: total }
  return ok<ContributionStats>(value)
}

export function decodeStarMapStatsRecord(data: Object): DecodeResult<StarMapStatsRecord> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapStatsRecord>('StarMapStatsRecord: expected object')
  }
  const activeSecondsR = reqNum(data, 'activeSeconds')
  if (!activeSecondsR.ok || activeSecondsR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.activeSeconds: ${activeSecondsR.error ?? 'missing or wrong type'}`) }
  const activeSeconds: number = activeSecondsR.value
  const aiOperationsR = reqNum(data, 'aiOperations')
  if (!aiOperationsR.ok || aiOperationsR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.aiOperations: ${aiOperationsR.error ?? 'missing or wrong type'}`) }
  const aiOperations: number = aiOperationsR.value
  const currentCharsR = reqNum(data, 'currentChars')
  if (!currentCharsR.ok || currentCharsR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.currentChars: ${currentCharsR.error ?? 'missing or wrong type'}`) }
  const currentChars: number = currentCharsR.value
  const deletedCharsR = reqNum(data, 'deletedChars')
  if (!deletedCharsR.ok || deletedCharsR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.deletedChars: ${deletedCharsR.error ?? 'missing or wrong type'}`) }
  const deletedChars: number = deletedCharsR.value
  const edgeOperationsR = reqNum(data, 'edgeOperations')
  if (!edgeOperationsR.ok || edgeOperationsR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.edgeOperations: ${edgeOperationsR.error ?? 'missing or wrong type'}`) }
  const edgeOperations: number = edgeOperationsR.value
  const embedOperationsR = reqNum(data, 'embedOperations')
  if (!embedOperationsR.ok || embedOperationsR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.embedOperations: ${embedOperationsR.error ?? 'missing or wrong type'}`) }
  const embedOperations: number = embedOperationsR.value
  const humanOperationsR = reqNum(data, 'humanOperations')
  if (!humanOperationsR.ok || humanOperationsR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.humanOperations: ${humanOperationsR.error ?? 'missing or wrong type'}`) }
  const humanOperations: number = humanOperationsR.value
  const insertedCharsR = reqNum(data, 'insertedChars')
  if (!insertedCharsR.ok || insertedCharsR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.insertedChars: ${insertedCharsR.error ?? 'missing or wrong type'}`) }
  const insertedChars: number = insertedCharsR.value
  const linkOperationsR = reqNum(data, 'linkOperations')
  if (!linkOperationsR.ok || linkOperationsR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.linkOperations: ${linkOperationsR.error ?? 'missing or wrong type'}`) }
  const linkOperations: number = linkOperationsR.value
  const modifiedCharsR = reqNum(data, 'modifiedChars')
  if (!modifiedCharsR.ok || modifiedCharsR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.modifiedChars: ${modifiedCharsR.error ?? 'missing or wrong type'}`) }
  const modifiedChars: number = modifiedCharsR.value
  const nodeOperationsR = reqNum(data, 'nodeOperations')
  if (!nodeOperationsR.ok || nodeOperationsR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.nodeOperations: ${nodeOperationsR.error ?? 'missing or wrong type'}`) }
  const nodeOperations: number = nodeOperationsR.value
  const projectIdR = nullStr(data, 'projectId')
  if (!projectIdR.ok) { return err<StarMapStatsRecord>(`StarMapStatsRecord.projectId: ${projectIdR.error ?? 'invalid'}`) }
  const projectId: string | null = projectIdR.value ?? null
  const starmapIdR = reqStr(data, 'starmapId')
  if (!starmapIdR.ok || starmapIdR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.starmapId: ${starmapIdR.error ?? 'missing or wrong type'}`) }
  const starmapId: string = starmapIdR.value
  const titleR = reqStr(data, 'title')
  if (!titleR.ok || titleR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.title: ${titleR.error ?? 'missing or wrong type'}`) }
  const title: string = titleR.value
  const totalOperationsR = reqNum(data, 'totalOperations')
  if (!totalOperationsR.ok || totalOperationsR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.totalOperations: ${totalOperationsR.error ?? 'missing or wrong type'}`) }
  const totalOperations: number = totalOperationsR.value
  const value: StarMapStatsRecord = { activeSeconds: activeSeconds, aiOperations: aiOperations, currentChars: currentChars, deletedChars: deletedChars, edgeOperations: edgeOperations, embedOperations: embedOperations, humanOperations: humanOperations, insertedChars: insertedChars, linkOperations: linkOperations, modifiedChars: modifiedChars, nodeOperations: nodeOperations, projectId: projectId, starmapId: starmapId, title: title, totalOperations: totalOperations }
  return ok<StarMapStatsRecord>(value)
}

export function decodeStarMapStats(data: Object): DecodeResult<StarMapStatsSummary> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapStatsSummary>('StarMapStatsSummary: expected object')
  }
  const activeSecondsR = reqNum(data, 'activeSeconds')
  if (!activeSecondsR.ok || activeSecondsR.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.activeSeconds: ${activeSecondsR.error ?? 'missing or wrong type'}`) }
  const activeSeconds: number = activeSecondsR.value
  const aiOperationsR = reqNum(data, 'aiOperations')
  if (!aiOperationsR.ok || aiOperationsR.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.aiOperations: ${aiOperationsR.error ?? 'missing or wrong type'}`) }
  const aiOperations: number = aiOperationsR.value
  const currentCharsR = reqNum(data, 'currentChars')
  if (!currentCharsR.ok || currentCharsR.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.currentChars: ${currentCharsR.error ?? 'missing or wrong type'}`) }
  const currentChars: number = currentCharsR.value
  const deletedCharsR = reqNum(data, 'deletedChars')
  if (!deletedCharsR.ok || deletedCharsR.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.deletedChars: ${deletedCharsR.error ?? 'missing or wrong type'}`) }
  const deletedChars: number = deletedCharsR.value
  const historyScopeR = reqStr(data, 'historyScope')
  if (!historyScopeR.ok || historyScopeR.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.historyScope: ${historyScopeR.error ?? 'missing or wrong type'}`) }
  const historyScope: string = historyScopeR.value
  const humanOperationsR = reqNum(data, 'humanOperations')
  if (!humanOperationsR.ok || humanOperationsR.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.humanOperations: ${humanOperationsR.error ?? 'missing or wrong type'}`) }
  const humanOperations: number = humanOperationsR.value
  const insertedCharsR = reqNum(data, 'insertedChars')
  if (!insertedCharsR.ok || insertedCharsR.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.insertedChars: ${insertedCharsR.error ?? 'missing or wrong type'}`) }
  const insertedChars: number = insertedCharsR.value
  const modifiedCharsR = reqNum(data, 'modifiedChars')
  if (!modifiedCharsR.ok || modifiedCharsR.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.modifiedChars: ${modifiedCharsR.error ?? 'missing or wrong type'}`) }
  const modifiedChars: number = modifiedCharsR.value
  const projectIdR = nullStr(data, 'projectId')
  if (!projectIdR.ok) { return err<StarMapStatsSummary>(`StarMapStatsSummary.projectId: ${projectIdR.error ?? 'invalid'}`) }
  const projectId: string | null = projectIdR.value ?? null
  const rangeR = reqObj(data, 'range')
  if (!rangeR.ok || rangeR.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.range: ${rangeR.error ?? 'missing object'}`) }
  const rangeDecoded = decodeDateRange(rangeR.value)
  if (!rangeDecoded.ok || rangeDecoded.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.range: ${rangeDecoded.error ?? 'decode failed'}`) }
  const range: DateRange = rangeDecoded.value
  const starmapsR = reqArray(data, 'starmaps')
  if (!starmapsR.ok) { return err<StarMapStatsSummary>(`StarMapStatsSummary.starmaps: ${starmapsR.error ?? 'invalid'}`) }
  const starmapsSrc: Object[] = starmapsR.value ?? []
  const starmaps: StarMapStatsRecord[] = []
  {
    for (let i = 0; i < starmapsSrc.length; i++) {
      const item: Object = starmapsSrc[i]
      const itemR = decodeStarMapStatsRecord(item)
      if (!itemR.ok || itemR.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.starmaps: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      starmaps.push(itemR.value)
    }
  }
  const totalOperationsR = reqNum(data, 'totalOperations')
  if (!totalOperationsR.ok || totalOperationsR.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.totalOperations: ${totalOperationsR.error ?? 'missing or wrong type'}`) }
  const totalOperations: number = totalOperationsR.value
  const totalRecordsR = reqNum(data, 'totalRecords')
  if (!totalRecordsR.ok || totalRecordsR.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.totalRecords: ${totalRecordsR.error ?? 'missing or wrong type'}`) }
  const totalRecords: number = totalRecordsR.value
  const value: StarMapStatsSummary = { activeSeconds: activeSeconds, aiOperations: aiOperations, currentChars: currentChars, deletedChars: deletedChars, historyScope: historyScope, humanOperations: humanOperations, insertedChars: insertedChars, modifiedChars: modifiedChars, projectId: projectId, range: range, starmaps: starmaps, totalOperations: totalOperations, totalRecords: totalRecords }
  return ok<StarMapStatsSummary>(value)
}

export function decodeWritingStatsExplorer(data: Object): DecodeResult<WritingStatsExplorer> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsExplorer>('WritingStatsExplorer: expected object')
  }
  const contributionsR = optObj(data, 'contributions')
  if (!contributionsR.ok) { return err<WritingStatsExplorer>(`WritingStatsExplorer.contributions: ${contributionsR.error ?? 'invalid'}`) }
  let contributions: ContributionStats | undefined = undefined
  if (contributionsR.value !== undefined) {
    const contributionsDecoded = decodeContributionStats(contributionsR.value)
    if (!contributionsDecoded.ok || contributionsDecoded.value === undefined) { return err<WritingStatsExplorer>(`WritingStatsExplorer.contributions: ${contributionsDecoded.error ?? 'decode failed'}`) }
    contributions = contributionsDecoded.value
  }
  const historyScopeR = reqStr(data, 'historyScope')
  if (!historyScopeR.ok || historyScopeR.value === undefined) { return err<WritingStatsExplorer>(`WritingStatsExplorer.historyScope: ${historyScopeR.error ?? 'missing or wrong type'}`) }
  const historyScope: string = historyScopeR.value
  const lifetimeR = reqObj(data, 'lifetime')
  if (!lifetimeR.ok || lifetimeR.value === undefined) { return err<WritingStatsExplorer>(`WritingStatsExplorer.lifetime: ${lifetimeR.error ?? 'missing object'}`) }
  const lifetimeDecoded = decodeWritingStatsLifetime(lifetimeR.value)
  if (!lifetimeDecoded.ok || lifetimeDecoded.value === undefined) { return err<WritingStatsExplorer>(`WritingStatsExplorer.lifetime: ${lifetimeDecoded.error ?? 'decode failed'}`) }
  const lifetime: WritingStatsLifetime = lifetimeDecoded.value
  const periodCardsR = reqArray(data, 'periodCards')
  if (!periodCardsR.ok) { return err<WritingStatsExplorer>(`WritingStatsExplorer.periodCards: ${periodCardsR.error ?? 'invalid'}`) }
  const periodCardsSrc: Object[] = periodCardsR.value ?? []
  const periodCards: WritingStatsPeriodCard[] = []
  {
    for (let i = 0; i < periodCardsSrc.length; i++) {
      const item: Object = periodCardsSrc[i]
      const itemR = decodeWritingStatsPeriodCard(item)
      if (!itemR.ok || itemR.value === undefined) { return err<WritingStatsExplorer>(`WritingStatsExplorer.periodCards: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      periodCards.push(itemR.value)
    }
  }
  const selectedR = reqObj(data, 'selected')
  if (!selectedR.ok || selectedR.value === undefined) { return err<WritingStatsExplorer>(`WritingStatsExplorer.selected: ${selectedR.error ?? 'missing object'}`) }
  const selectedDecoded = decodeWritingStatsSelectedPeriod(selectedR.value)
  if (!selectedDecoded.ok || selectedDecoded.value === undefined) { return err<WritingStatsExplorer>(`WritingStatsExplorer.selected: ${selectedDecoded.error ?? 'decode failed'}`) }
  const selected: WritingStatsSelectedPeriod = selectedDecoded.value
  const starMapR = optObj(data, 'starMap')
  if (!starMapR.ok) { return err<WritingStatsExplorer>(`WritingStatsExplorer.starMap: ${starMapR.error ?? 'invalid'}`) }
  let starMap: StarMapStatsSummary | undefined = undefined
  if (starMapR.value !== undefined) {
    const starMapDecoded = decodeStarMapStats(starMapR.value)
    if (!starMapDecoded.ok || starMapDecoded.value === undefined) { return err<WritingStatsExplorer>(`WritingStatsExplorer.starMap: ${starMapDecoded.error ?? 'decode failed'}`) }
    starMap = starMapDecoded.value
  }
  const value: WritingStatsExplorer = { contributions: contributions, historyScope: historyScope, lifetime: lifetime, periodCards: periodCards, selected: selected, starMap: starMap }
  return ok<WritingStatsExplorer>(value)
}

export function decodeWritingStatsHeatmap(data: Object): DecodeResult<WritingStatsHeatmap> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsHeatmap>('WritingStatsHeatmap: expected object')
  }
  const daysR = reqArray(data, 'days')
  if (!daysR.ok) { return err<WritingStatsHeatmap>(`WritingStatsHeatmap.days: ${daysR.error ?? 'invalid'}`) }
  const daysSrc: Object[] = daysR.value ?? []
  const days: WritingStatsHeatmapDay[] = []
  {
    for (let i = 0; i < daysSrc.length; i++) {
      const item: Object = daysSrc[i]
      const itemR = decodeWritingStatsHeatmapDay(item)
      if (!itemR.ok || itemR.value === undefined) { return err<WritingStatsHeatmap>(`WritingStatsHeatmap.days: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      days.push(itemR.value)
    }
  }
  const endDateR = reqStr(data, 'endDate')
  if (!endDateR.ok || endDateR.value === undefined) { return err<WritingStatsHeatmap>(`WritingStatsHeatmap.endDate: ${endDateR.error ?? 'missing or wrong type'}`) }
  const endDate: string = endDateR.value
  const historyScopeR = reqStr(data, 'historyScope')
  if (!historyScopeR.ok || historyScopeR.value === undefined) { return err<WritingStatsHeatmap>(`WritingStatsHeatmap.historyScope: ${historyScopeR.error ?? 'missing or wrong type'}`) }
  const historyScope: string = historyScopeR.value
  const startDateR = reqStr(data, 'startDate')
  if (!startDateR.ok || startDateR.value === undefined) { return err<WritingStatsHeatmap>(`WritingStatsHeatmap.startDate: ${startDateR.error ?? 'missing or wrong type'}`) }
  const startDate: string = startDateR.value
  const yearR = reqNum(data, 'year')
  if (!yearR.ok || yearR.value === undefined) { return err<WritingStatsHeatmap>(`WritingStatsHeatmap.year: ${yearR.error ?? 'missing or wrong type'}`) }
  const year: number = yearR.value
  const value: WritingStatsHeatmap = { days: days, endDate: endDate, historyScope: historyScope, startDate: startDate, year: year }
  return ok<WritingStatsHeatmap>(value)
}

export function decodeWritingStatsHeatmapDay(data: Object): DecodeResult<WritingStatsHeatmapDay> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsHeatmapDay>('WritingStatsHeatmapDay: expected object')
  }
  const dateR = reqStr(data, 'date')
  if (!dateR.ok || dateR.value === undefined) { return err<WritingStatsHeatmapDay>(`WritingStatsHeatmapDay.date: ${dateR.error ?? 'missing or wrong type'}`) }
  const date: string = dateR.value
  const humanTypedCharsR = reqNum(data, 'humanTypedChars')
  if (!humanTypedCharsR.ok || humanTypedCharsR.value === undefined) { return err<WritingStatsHeatmapDay>(`WritingStatsHeatmapDay.humanTypedChars: ${humanTypedCharsR.error ?? 'missing or wrong type'}`) }
  const humanTypedChars: number = humanTypedCharsR.value
  const intensityR = reqNum(data, 'intensity')
  if (!intensityR.ok || intensityR.value === undefined) { return err<WritingStatsHeatmapDay>(`WritingStatsHeatmapDay.intensity: ${intensityR.error ?? 'missing or wrong type'}`) }
  const intensity: number = intensityR.value
  const statusR = reqStr(data, 'status')
  if (!statusR.ok || statusR.value === undefined) { return err<WritingStatsHeatmapDay>(`WritingStatsHeatmapDay.status: ${statusR.error ?? 'missing or wrong type'}`) }
  const status: string = statusR.value
  const value: WritingStatsHeatmapDay = { date: date, humanTypedChars: humanTypedChars, intensity: intensity, status: status }
  return ok<WritingStatsHeatmapDay>(value)
}

export function decodeWritingStatsLifetime(data: Object): DecodeResult<WritingStatsLifetime> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsLifetime>('WritingStatsLifetime: expected object')
  }
  const averageCharsPerDayR = nullNum(data, 'averageCharsPerDay')
  if (!averageCharsPerDayR.ok) { return err<WritingStatsLifetime>(`WritingStatsLifetime.averageCharsPerDay: ${averageCharsPerDayR.error ?? 'invalid'}`) }
  const averageCharsPerDay: number | null = averageCharsPerDayR.value ?? null
  const averageCharsPerHourR = nullNum(data, 'averageCharsPerHour')
  if (!averageCharsPerHourR.ok) { return err<WritingStatsLifetime>(`WritingStatsLifetime.averageCharsPerHour: ${averageCharsPerHourR.error ?? 'invalid'}`) }
  const averageCharsPerHour: number | null = averageCharsPerHourR.value ?? null
  const elapsedCalendarDaysR = reqNum(data, 'elapsedCalendarDays')
  if (!elapsedCalendarDaysR.ok || elapsedCalendarDaysR.value === undefined) { return err<WritingStatsLifetime>(`WritingStatsLifetime.elapsedCalendarDays: ${elapsedCalendarDaysR.error ?? 'missing or wrong type'}`) }
  const elapsedCalendarDays: number = elapsedCalendarDaysR.value
  const firstWritingDateR = nullStr(data, 'firstWritingDate')
  if (!firstWritingDateR.ok) { return err<WritingStatsLifetime>(`WritingStatsLifetime.firstWritingDate: ${firstWritingDateR.error ?? 'invalid'}`) }
  const firstWritingDate: string | null = firstWritingDateR.value ?? null
  const hasMeasuredTimingR = reqBool(data, 'hasMeasuredTiming')
  if (!hasMeasuredTimingR.ok || hasMeasuredTimingR.value === undefined) { return err<WritingStatsLifetime>(`WritingStatsLifetime.hasMeasuredTiming: ${hasMeasuredTimingR.error ?? 'missing or wrong type'}`) }
  const hasMeasuredTiming: boolean = hasMeasuredTimingR.value
  const lastWritingDateR = nullStr(data, 'lastWritingDate')
  if (!lastWritingDateR.ok) { return err<WritingStatsLifetime>(`WritingStatsLifetime.lastWritingDate: ${lastWritingDateR.error ?? 'invalid'}`) }
  const lastWritingDate: string | null = lastWritingDateR.value ?? null
  const measuredWritingSecondsR = reqNum(data, 'measuredWritingSeconds')
  if (!measuredWritingSecondsR.ok || measuredWritingSecondsR.value === undefined) { return err<WritingStatsLifetime>(`WritingStatsLifetime.measuredWritingSeconds: ${measuredWritingSecondsR.error ?? 'missing or wrong type'}`) }
  const measuredWritingSeconds: number = measuredWritingSecondsR.value
  const timedHumanTypedCharsR = reqNum(data, 'timedHumanTypedChars')
  if (!timedHumanTypedCharsR.ok || timedHumanTypedCharsR.value === undefined) { return err<WritingStatsLifetime>(`WritingStatsLifetime.timedHumanTypedChars: ${timedHumanTypedCharsR.error ?? 'missing or wrong type'}`) }
  const timedHumanTypedChars: number = timedHumanTypedCharsR.value
  const totalHumanTypedCharsR = reqNum(data, 'totalHumanTypedChars')
  if (!totalHumanTypedCharsR.ok || totalHumanTypedCharsR.value === undefined) { return err<WritingStatsLifetime>(`WritingStatsLifetime.totalHumanTypedChars: ${totalHumanTypedCharsR.error ?? 'missing or wrong type'}`) }
  const totalHumanTypedChars: number = totalHumanTypedCharsR.value
  const verifiedTypedCharsR = reqNum(data, 'verifiedTypedChars')
  if (!verifiedTypedCharsR.ok || verifiedTypedCharsR.value === undefined) { return err<WritingStatsLifetime>(`WritingStatsLifetime.verifiedTypedChars: ${verifiedTypedCharsR.error ?? 'missing or wrong type'}`) }
  const verifiedTypedChars: number = verifiedTypedCharsR.value
  const writingDaysR = reqNum(data, 'writingDays')
  if (!writingDaysR.ok || writingDaysR.value === undefined) { return err<WritingStatsLifetime>(`WritingStatsLifetime.writingDays: ${writingDaysR.error ?? 'missing or wrong type'}`) }
  const writingDays: number = writingDaysR.value
  const value: WritingStatsLifetime = { averageCharsPerDay: averageCharsPerDay, averageCharsPerHour: averageCharsPerHour, elapsedCalendarDays: elapsedCalendarDays, firstWritingDate: firstWritingDate, hasMeasuredTiming: hasMeasuredTiming, lastWritingDate: lastWritingDate, measuredWritingSeconds: measuredWritingSeconds, timedHumanTypedChars: timedHumanTypedChars, totalHumanTypedChars: totalHumanTypedChars, verifiedTypedChars: verifiedTypedChars, writingDays: writingDays }
  return ok<WritingStatsLifetime>(value)
}

export function decodeWritingStatsPeriodCard(data: Object): DecodeResult<WritingStatsPeriodCard> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsPeriodCard>('WritingStatsPeriodCard: expected object')
  }
  const averageCharsPerDayR = nullNum(data, 'averageCharsPerDay')
  if (!averageCharsPerDayR.ok) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.averageCharsPerDay: ${averageCharsPerDayR.error ?? 'invalid'}`) }
  const averageCharsPerDay: number | null = averageCharsPerDayR.value ?? null
  const averageCharsPerHourR = nullNum(data, 'averageCharsPerHour')
  if (!averageCharsPerHourR.ok) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.averageCharsPerHour: ${averageCharsPerHourR.error ?? 'invalid'}`) }
  const averageCharsPerHour: number | null = averageCharsPerHourR.value ?? null
  const hasMeasuredTimingR = reqBool(data, 'hasMeasuredTiming')
  if (!hasMeasuredTimingR.ok || hasMeasuredTimingR.value === undefined) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.hasMeasuredTiming: ${hasMeasuredTimingR.error ?? 'missing or wrong type'}`) }
  const hasMeasuredTiming: boolean = hasMeasuredTimingR.value
  const hasSelectionR = reqBool(data, 'hasSelection')
  if (!hasSelectionR.ok || hasSelectionR.value === undefined) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.hasSelection: ${hasSelectionR.error ?? 'missing or wrong type'}`) }
  const hasSelection: boolean = hasSelectionR.value
  const measuredWritingSecondsR = reqNum(data, 'measuredWritingSeconds')
  if (!measuredWritingSecondsR.ok || measuredWritingSecondsR.value === undefined) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.measuredWritingSeconds: ${measuredWritingSecondsR.error ?? 'missing or wrong type'}`) }
  const measuredWritingSeconds: number = measuredWritingSecondsR.value
  const presetR = reqStr(data, 'preset')
  if (!presetR.ok || presetR.value === undefined) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.preset: ${presetR.error ?? 'missing or wrong type'}`) }
  const preset: string = presetR.value
  const rangeR = nullObj(data, 'range')
  if (!rangeR.ok) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.range: ${rangeR.error ?? 'invalid'}`) }
  let range: DateRange | null = null
  if (rangeR.value !== null && rangeR.value !== undefined) {
    const rangeDecoded = decodeDateRange(rangeR.value)
    if (!rangeDecoded.ok || rangeDecoded.value === undefined) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.range: ${rangeDecoded.error ?? 'decode failed'}`) }
    range = rangeDecoded.value
  }
  const timedHumanTypedCharsR = reqNum(data, 'timedHumanTypedChars')
  if (!timedHumanTypedCharsR.ok || timedHumanTypedCharsR.value === undefined) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.timedHumanTypedChars: ${timedHumanTypedCharsR.error ?? 'missing or wrong type'}`) }
  const timedHumanTypedChars: number = timedHumanTypedCharsR.value
  const totalActiveSecondsR = reqNum(data, 'totalActiveSeconds')
  if (!totalActiveSecondsR.ok || totalActiveSecondsR.value === undefined) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.totalActiveSeconds: ${totalActiveSecondsR.error ?? 'missing or wrong type'}`) }
  const totalActiveSeconds: number = totalActiveSecondsR.value
  const totalHumanTypedCharsR = reqNum(data, 'totalHumanTypedChars')
  if (!totalHumanTypedCharsR.ok || totalHumanTypedCharsR.value === undefined) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.totalHumanTypedChars: ${totalHumanTypedCharsR.error ?? 'missing or wrong type'}`) }
  const totalHumanTypedChars: number = totalHumanTypedCharsR.value
  const verifiedTypedCharsR = reqNum(data, 'verifiedTypedChars')
  if (!verifiedTypedCharsR.ok || verifiedTypedCharsR.value === undefined) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.verifiedTypedChars: ${verifiedTypedCharsR.error ?? 'missing or wrong type'}`) }
  const verifiedTypedChars: number = verifiedTypedCharsR.value
  const writingDaysR = reqNum(data, 'writingDays')
  if (!writingDaysR.ok || writingDaysR.value === undefined) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.writingDays: ${writingDaysR.error ?? 'missing or wrong type'}`) }
  const writingDays: number = writingDaysR.value
  const value: WritingStatsPeriodCard = { averageCharsPerDay: averageCharsPerDay, averageCharsPerHour: averageCharsPerHour, hasMeasuredTiming: hasMeasuredTiming, hasSelection: hasSelection, measuredWritingSeconds: measuredWritingSeconds, preset: preset, range: range, timedHumanTypedChars: timedHumanTypedChars, totalActiveSeconds: totalActiveSeconds, totalHumanTypedChars: totalHumanTypedChars, verifiedTypedChars: verifiedTypedChars, writingDays: writingDays }
  return ok<WritingStatsPeriodCard>(value)
}

export function decodeWritingStatsRecord(data: Object): DecodeResult<WritingStatsRecord> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsRecord>('WritingStatsRecord: expected object')
  }
  const dateR = nullStr(data, 'date')
  if (!dateR.ok) { return err<WritingStatsRecord>(`WritingStatsRecord.date: ${dateR.error ?? 'invalid'}`) }
  const date: string | null = dateR.value ?? null
  const endDateR = nullStr(data, 'endDate')
  if (!endDateR.ok) { return err<WritingStatsRecord>(`WritingStatsRecord.endDate: ${endDateR.error ?? 'invalid'}`) }
  const endDate: string | null = endDateR.value ?? null
  const valueR = nullNum(data, 'value')
  if (!valueR.ok) { return err<WritingStatsRecord>(`WritingStatsRecord.value: ${valueR.error ?? 'invalid'}`) }
  const value: number | null = valueR.value ?? null
  const __wireDecoded: WritingStatsRecord = { date: date, endDate: endDate, value: value }
  return ok<WritingStatsRecord>(__wireDecoded)
}

export function decodeWritingStatsRecords(data: Object): DecodeResult<WritingStatsRecords> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsRecords>('WritingStatsRecords: expected object')
  }
  const bestDayR = reqObj(data, 'bestDay')
  if (!bestDayR.ok || bestDayR.value === undefined) { return err<WritingStatsRecords>(`WritingStatsRecords.bestDay: ${bestDayR.error ?? 'missing object'}`) }
  const bestDayDecoded = decodeWritingStatsRecord(bestDayR.value)
  if (!bestDayDecoded.ok || bestDayDecoded.value === undefined) { return err<WritingStatsRecords>(`WritingStatsRecords.bestDay: ${bestDayDecoded.error ?? 'decode failed'}`) }
  const bestDay: WritingStatsRecord = bestDayDecoded.value
  const fastestHourR = reqObj(data, 'fastestHour')
  if (!fastestHourR.ok || fastestHourR.value === undefined) { return err<WritingStatsRecords>(`WritingStatsRecords.fastestHour: ${fastestHourR.error ?? 'missing object'}`) }
  const fastestHourDecoded = decodeWritingStatsRecord(fastestHourR.value)
  if (!fastestHourDecoded.ok || fastestHourDecoded.value === undefined) { return err<WritingStatsRecords>(`WritingStatsRecords.fastestHour: ${fastestHourDecoded.error ?? 'decode failed'}`) }
  const fastestHour: WritingStatsRecord = fastestHourDecoded.value
  const longestSessionR = reqObj(data, 'longestSession')
  if (!longestSessionR.ok || longestSessionR.value === undefined) { return err<WritingStatsRecords>(`WritingStatsRecords.longestSession: ${longestSessionR.error ?? 'missing object'}`) }
  const longestSessionDecoded = decodeWritingStatsRecord(longestSessionR.value)
  if (!longestSessionDecoded.ok || longestSessionDecoded.value === undefined) { return err<WritingStatsRecords>(`WritingStatsRecords.longestSession: ${longestSessionDecoded.error ?? 'decode failed'}`) }
  const longestSession: WritingStatsRecord = longestSessionDecoded.value
  const longestStreakR = reqObj(data, 'longestStreak')
  if (!longestStreakR.ok || longestStreakR.value === undefined) { return err<WritingStatsRecords>(`WritingStatsRecords.longestStreak: ${longestStreakR.error ?? 'missing object'}`) }
  const longestStreakDecoded = decodeWritingStatsRecord(longestStreakR.value)
  if (!longestStreakDecoded.ok || longestStreakDecoded.value === undefined) { return err<WritingStatsRecords>(`WritingStatsRecords.longestStreak: ${longestStreakDecoded.error ?? 'decode failed'}`) }
  const longestStreak: WritingStatsRecord = longestStreakDecoded.value
  const value: WritingStatsRecords = { bestDay: bestDay, fastestHour: fastestHour, longestSession: longestSession, longestStreak: longestStreak }
  return ok<WritingStatsRecords>(value)
}

export function decodeWritingStatsSelectedPeriod(data: Object): DecodeResult<WritingStatsSelectedPeriod> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsSelectedPeriod>('WritingStatsSelectedPeriod: expected object')
  }
  const averageCharsPerDayR = nullNum(data, 'averageCharsPerDay')
  if (!averageCharsPerDayR.ok) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.averageCharsPerDay: ${averageCharsPerDayR.error ?? 'invalid'}`) }
  const averageCharsPerDay: number | null = averageCharsPerDayR.value ?? null
  const averageCharsPerHourR = nullNum(data, 'averageCharsPerHour')
  if (!averageCharsPerHourR.ok) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.averageCharsPerHour: ${averageCharsPerHourR.error ?? 'invalid'}`) }
  const averageCharsPerHour: number | null = averageCharsPerHourR.value ?? null
  const hasMeasuredTimingR = reqBool(data, 'hasMeasuredTiming')
  if (!hasMeasuredTimingR.ok || hasMeasuredTimingR.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.hasMeasuredTiming: ${hasMeasuredTimingR.error ?? 'missing or wrong type'}`) }
  const hasMeasuredTiming: boolean = hasMeasuredTimingR.value
  const heatmapDaysR = reqArray(data, 'heatmapDays')
  if (!heatmapDaysR.ok) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.heatmapDays: ${heatmapDaysR.error ?? 'invalid'}`) }
  const heatmapDaysSrc: Object[] = heatmapDaysR.value ?? []
  const heatmapDays: WritingStatsHeatmapDay[] = []
  {
    for (let i = 0; i < heatmapDaysSrc.length; i++) {
      const item: Object = heatmapDaysSrc[i]
      const itemR = decodeWritingStatsHeatmapDay(item)
      if (!itemR.ok || itemR.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.heatmapDays: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      heatmapDays.push(itemR.value)
    }
  }
  const measuredWritingSecondsR = reqNum(data, 'measuredWritingSeconds')
  if (!measuredWritingSecondsR.ok || measuredWritingSecondsR.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.measuredWritingSeconds: ${measuredWritingSecondsR.error ?? 'missing or wrong type'}`) }
  const measuredWritingSeconds: number = measuredWritingSecondsR.value
  const presetR = reqStr(data, 'preset')
  if (!presetR.ok || presetR.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.preset: ${presetR.error ?? 'missing or wrong type'}`) }
  const preset: string = presetR.value
  const rangeR = reqObj(data, 'range')
  if (!rangeR.ok || rangeR.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.range: ${rangeR.error ?? 'missing object'}`) }
  const rangeDecoded = decodeDateRange(rangeR.value)
  if (!rangeDecoded.ok || rangeDecoded.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.range: ${rangeDecoded.error ?? 'decode failed'}`) }
  const range: DateRange = rangeDecoded.value
  const recordsR = reqObj(data, 'records')
  if (!recordsR.ok || recordsR.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.records: ${recordsR.error ?? 'missing object'}`) }
  const recordsDecoded = decodeWritingStatsRecords(recordsR.value)
  if (!recordsDecoded.ok || recordsDecoded.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.records: ${recordsDecoded.error ?? 'decode failed'}`) }
  const records: WritingStatsRecords = recordsDecoded.value
  const timedHumanTypedCharsR = reqNum(data, 'timedHumanTypedChars')
  if (!timedHumanTypedCharsR.ok || timedHumanTypedCharsR.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.timedHumanTypedChars: ${timedHumanTypedCharsR.error ?? 'missing or wrong type'}`) }
  const timedHumanTypedChars: number = timedHumanTypedCharsR.value
  const totalActiveSecondsR = reqNum(data, 'totalActiveSeconds')
  if (!totalActiveSecondsR.ok || totalActiveSecondsR.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.totalActiveSeconds: ${totalActiveSecondsR.error ?? 'missing or wrong type'}`) }
  const totalActiveSeconds: number = totalActiveSecondsR.value
  const totalHumanTypedCharsR = reqNum(data, 'totalHumanTypedChars')
  if (!totalHumanTypedCharsR.ok || totalHumanTypedCharsR.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.totalHumanTypedChars: ${totalHumanTypedCharsR.error ?? 'missing or wrong type'}`) }
  const totalHumanTypedChars: number = totalHumanTypedCharsR.value
  const trendR = reqObj(data, 'trend')
  if (!trendR.ok || trendR.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.trend: ${trendR.error ?? 'missing object'}`) }
  const trendDecoded = decodeWritingStatsTrend(trendR.value)
  if (!trendDecoded.ok || trendDecoded.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.trend: ${trendDecoded.error ?? 'decode failed'}`) }
  const trend: WritingStatsTrend = trendDecoded.value
  const verifiedTypedCharsR = reqNum(data, 'verifiedTypedChars')
  if (!verifiedTypedCharsR.ok || verifiedTypedCharsR.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.verifiedTypedChars: ${verifiedTypedCharsR.error ?? 'missing or wrong type'}`) }
  const verifiedTypedChars: number = verifiedTypedCharsR.value
  const writingDaysR = reqNum(data, 'writingDays')
  if (!writingDaysR.ok || writingDaysR.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.writingDays: ${writingDaysR.error ?? 'missing or wrong type'}`) }
  const writingDays: number = writingDaysR.value
  const value: WritingStatsSelectedPeriod = { averageCharsPerDay: averageCharsPerDay, averageCharsPerHour: averageCharsPerHour, hasMeasuredTiming: hasMeasuredTiming, heatmapDays: heatmapDays, measuredWritingSeconds: measuredWritingSeconds, preset: preset, range: range, records: records, timedHumanTypedChars: timedHumanTypedChars, totalActiveSeconds: totalActiveSeconds, totalHumanTypedChars: totalHumanTypedChars, trend: trend, verifiedTypedChars: verifiedTypedChars, writingDays: writingDays }
  return ok<WritingStatsSelectedPeriod>(value)
}

export function decodeWritingStatsTrend(data: Object): DecodeResult<WritingStatsTrend> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsTrend>('WritingStatsTrend: expected object')
  }
  const granularityR = reqStr(data, 'granularity')
  if (!granularityR.ok || granularityR.value === undefined) { return err<WritingStatsTrend>(`WritingStatsTrend.granularity: ${granularityR.error ?? 'missing or wrong type'}`) }
  const granularity: string = granularityR.value
  const pointsR = reqArray(data, 'points')
  if (!pointsR.ok) { return err<WritingStatsTrend>(`WritingStatsTrend.points: ${pointsR.error ?? 'invalid'}`) }
  const pointsSrc: Object[] = pointsR.value ?? []
  const points: WritingStatsTrendPoint[] = []
  {
    for (let i = 0; i < pointsSrc.length; i++) {
      const item: Object = pointsSrc[i]
      const itemR = decodeWritingStatsTrendPoint(item)
      if (!itemR.ok || itemR.value === undefined) { return err<WritingStatsTrend>(`WritingStatsTrend.points: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      points.push(itemR.value)
    }
  }
  const value: WritingStatsTrend = { granularity: granularity, points: points }
  return ok<WritingStatsTrend>(value)
}

export function decodeWritingStatsTrendPoint(data: Object): DecodeResult<WritingStatsTrendPoint> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsTrendPoint>('WritingStatsTrendPoint: expected object')
  }
  const dateR = reqStr(data, 'date')
  if (!dateR.ok || dateR.value === undefined) { return err<WritingStatsTrendPoint>(`WritingStatsTrendPoint.date: ${dateR.error ?? 'missing or wrong type'}`) }
  const date: string = dateR.value
  const humanTypedCharsR = reqNum(data, 'humanTypedChars')
  if (!humanTypedCharsR.ok || humanTypedCharsR.value === undefined) { return err<WritingStatsTrendPoint>(`WritingStatsTrendPoint.humanTypedChars: ${humanTypedCharsR.error ?? 'missing or wrong type'}`) }
  const humanTypedChars: number = humanTypedCharsR.value
  const value: WritingStatsTrendPoint = { date: date, humanTypedChars: humanTypedChars }
  return ok<WritingStatsTrendPoint>(value)
}

// </wire-generated>
