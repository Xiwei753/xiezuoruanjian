import { ResultEnvelope } from '../../../corebridge/dto/ResultEnvelope'
import { StarMapLibraryView } from '../../../corebridge/dto/StarMapDtos'

export const GLOBAL_LIBRARY_SCOPE: string = '{"kind":"global"}'

export interface StarMapLibrarySnapshot {
  view: StarMapLibraryView | null
  error: string
}

export interface StarMapLibrarySnapshotPair {
  global: StarMapLibrarySnapshot
  project: StarMapLibrarySnapshot
  registeredNodeIds: string[]
}

export function emptyLibrarySnapshot(): StarMapLibrarySnapshot {
  return { view: null, error: '' }
}

/** 一次刷新只读每个库一次；新一轮刷新作废尚未返回的旧结果。 */
export class StarMapLibrarySnapshots {
  private generation: number = 0

  private async read(scope: string,
    list: (scope: string) => Promise<ResultEnvelope<StarMapLibraryView>>): Promise<StarMapLibrarySnapshot> {
    if (scope.length === 0) {
      return emptyLibrarySnapshot()
    }
    try {
      const result = await list(scope)
      if (result.success && result.data !== undefined) {
        return { view: result.data, error: '' }
      }
      return { view: null, error: result.userMessage ?? '加载素材库失败' }
    } catch (_error) {
      return { view: null, error: '加载素材库失败' }
    }
  }

  async refresh(projectScope: string,
    list: (scope: string) => Promise<ResultEnvelope<StarMapLibraryView>>): Promise<StarMapLibrarySnapshotPair | null> {
    const generation = ++this.generation
    const global = await this.read(GLOBAL_LIBRARY_SCOPE, list)
    if (generation !== this.generation) {
      return null
    }
    const project = await this.read(projectScope, list)
    if (generation !== this.generation) {
      return null
    }
    const registeredNodeIds: Set<string> = new Set<string>()
    for (const snapshot of [global, project]) {
      for (const item of snapshot.view?.entries ?? []) {
        const target = item.entry.target
        if (target.kind === 'node' && target.assetId.length > 0) {
          registeredNodeIds.add(target.assetId)
        }
      }
    }
    return { global: global, project: project, registeredNodeIds: Array.from(registeredNodeIds) }
  }
}
