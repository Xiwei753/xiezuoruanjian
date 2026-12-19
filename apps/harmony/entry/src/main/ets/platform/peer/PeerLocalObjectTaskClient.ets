// PeerLocalObjectTaskClient — ArkUI 线程侧的附近设备对象扫描 TaskPool 客户端。
//
// 主线程只提交 root、设备 ID 并等待轻量结果，不在主线程枚举文件或计算 MD5；
// 任务失败时由调用方按附近设备同步错误处理。

import { taskpool } from '@kit.ArkTS'
import { scanPeerObjectsTask } from './PeerLocalObjectTasks'
import { PeerScanObject } from './PeerLocalObjectProtocol'

export class PeerLocalObjectTaskClient {
  private static instance: PeerLocalObjectTaskClient

  private constructor() {}

  static getInstance(): PeerLocalObjectTaskClient {
    if (!PeerLocalObjectTaskClient.instance) {
      PeerLocalObjectTaskClient.instance = new PeerLocalObjectTaskClient()
    }
    return PeerLocalObjectTaskClient.instance
  }

  async scan(root: string, localDeviceId: string): Promise<PeerScanObject[]> {
    const result: Object = await taskpool.execute(scanPeerObjectsTask, root, localDeviceId)
    const raw: string = result as string
    const objects: PeerScanObject[] = JSON.parse(raw) as PeerScanObject[]
    return objects
  }
}
