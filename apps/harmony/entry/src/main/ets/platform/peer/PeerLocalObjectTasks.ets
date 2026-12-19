// PeerLocalObjectTasks — 在 TaskPool 线程执行的对象枚举任务。
//
// 任务参数和返回值都是可序列化字符串；递归枚举、manifest 解析、文件读取、
// MD5 和 Base64 都不在 ArkUI 线程运行，避免数千个对象造成 THREAD_BLOCK。

import { PeerLocalObjectScanner } from './PeerLocalObjectScanner'
import { PeerScanObject } from './PeerLocalObjectProtocol'

@Concurrent
export function scanPeerObjectsTask(root: string, localDeviceId: string): string {
  const objects: PeerScanObject[] =
    new PeerLocalObjectScanner(root, localDeviceId).listLocalObjects()
  return JSON.stringify(objects)
}
