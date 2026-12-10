// SyncRunPresentationState — 进程内同步运行展示快照，不替代 Core 持久状态。

import { SyncOutcome } from './SyncRunTypes'
import { SyncPhaseProgress } from '../../../corebridge/dto/SyncDtos'

export type SyncEntrySource = 'manual' | 'auto'
export type SyncDisplayPhase = 'idle' | 'in_progress' | 'success' | 'failed'

export interface SyncRunSnapshot {
  phase: SyncDisplayPhase
  source: SyncEntrySource
  startedAtMs: number | null
  finishedAtMs: number | null
  outcome: SyncOutcome | null
  progress?: SyncPhaseProgress
  requestedByUser?: boolean
}

export function syncProgressLabel(progress?: SyncPhaseProgress): string {
  if (progress === undefined || progress.phase === null) {
    return '正在同步…'
  }
  let label: string
  switch (progress.phase) {
    case 'prepare': label = '正在准备同步…'; break
    case 'provider_init': label = '正在连接远端…'; break
    case 'remote_probe':
    case 'remote_revision':
    case 'remote_projects': label = '正在检查远端变化…'; break
    case 'plan':
    case 'staging': label = '正在整理待同步内容…'; break
    case 'transfer': label = '正在接收变更…'; break
    case 'commit': label = '正在保存同步结果…'; break
    case 'remote_publish': label = '正在提交到远端…'; break
    default: return '正在同步…'
  }
  if ((progress.phase === 'transfer' || progress.phase === 'commit') && progress.total_targets > 0 &&
      progress.finished_targets < progress.total_targets) {
    return `${label} 已处理 ${progress.finished_targets}/${progress.total_targets} 组`
  }
  return label
}

export type SyncRunListener = (snapshot: SyncRunSnapshot) => void

export class SyncRunPresentationState {
  private static instance: SyncRunPresentationState | null = null
  private current: SyncRunSnapshot = {
    phase: 'idle',
    source: 'manual',
    startedAtMs: null,
    finishedAtMs: null,
    outcome: null
  }
  private listeners: SyncRunListener[] = []

  private constructor() {
  }

  static getInstance(): SyncRunPresentationState {
    if (SyncRunPresentationState.instance === null) {
      SyncRunPresentationState.instance = new SyncRunPresentationState()
    }
    return SyncRunPresentationState.instance
  }

  snapshot(): SyncRunSnapshot {
    return this.copySnapshot(this.current)
  }

  subscribe(listener: SyncRunListener): () => void {
    this.listeners.push(listener)
    return (): void => {
      this.listeners = this.listeners.filter((current: SyncRunListener) => current !== listener)
    }
  }

  begin(source: SyncEntrySource): void {
    this.current = {
      phase: 'in_progress',
      source: source,
      startedAtMs: Date.now(),
      finishedAtMs: null,
      outcome: null
    }
    this.notifyListeners()
  }

  revealProgress(): void {
    if (this.current.phase === 'in_progress' && this.current.source === 'auto' &&
        this.current.requestedByUser !== true) {
      this.current.requestedByUser = true
      this.notifyListeners()
    }
  }

  updateProgress(progress: SyncPhaseProgress): void {
    if (this.current.phase !== 'in_progress' || progress.phase === null) {
      return
    }
    const previous: SyncPhaseProgress | undefined = this.current.progress
    if (previous?.phase === progress.phase && previous.finished_targets === progress.finished_targets &&
        previous.total_targets === progress.total_targets) {
      return
    }
    this.current.progress = progress
    this.notifyListeners()
  }

  finish(outcome: SyncOutcome): void {
    const previous: SyncRunSnapshot = this.current
    this.current = {
      phase: outcome.phase === 'success' ? 'success' : 'failed',
      source: previous.source,
      startedAtMs: previous.startedAtMs,
      finishedAtMs: Date.now(),
      outcome: this.copyOutcome(outcome)
    }
    this.notifyListeners()
  }

  private notifyListeners(): void {
    const listeners: SyncRunListener[] = this.listeners.slice()
    for (const listener of listeners) {
      try {
        listener(this.snapshot())
      } catch (_) {
        // 一个销毁中的页面监听器不能阻断其他同步状态订阅者。
      }
    }
  }

  private copySnapshot(snapshot: SyncRunSnapshot): SyncRunSnapshot {
    return {
      phase: snapshot.phase,
      source: snapshot.source,
      startedAtMs: snapshot.startedAtMs,
      finishedAtMs: snapshot.finishedAtMs,
      outcome: snapshot.outcome === null ? null : this.copyOutcome(snapshot.outcome),
      requestedByUser: snapshot.requestedByUser,
      progress: snapshot.progress === undefined ? undefined : {
        phase: snapshot.progress.phase,
        finished_targets: snapshot.progress.finished_targets,
        total_targets: snapshot.progress.total_targets
      }
    }
  }

  private copyOutcome(outcome: SyncOutcome): SyncOutcome {
    let messageArgs: Record<string, string> | undefined = undefined
    if (outcome.messageArgs !== undefined) {
      const originArgs: Record<string, string> = outcome.messageArgs
      const clonedArgs: Record<string, string> = {}
      const keys: string[] = Object.keys(originArgs)
      for (let i = 0; i < keys.length; i++) {
        clonedArgs[keys[i]] = originArgs[keys[i]]
      }
      messageArgs = clonedArgs
    }
    const copy: SyncOutcome = {
      phase: outcome.phase,
      message: outcome.message,
      messageKey: outcome.messageKey,
      messageArgs: messageArgs,
      operationId: outcome.operationId,
      failureStage: outcome.failureStage,
      errorCategory: outcome.errorCategory,
      errorCode: outcome.errorCode,
      rawError: outcome.rawError,
      totalDownloaded: outcome.totalDownloaded,
      totalUploaded: outcome.totalUploaded,
      totalConflicts: outcome.totalConflicts,
      overallStatus: outcome.overallStatus
    }
    return copy
  }
}
