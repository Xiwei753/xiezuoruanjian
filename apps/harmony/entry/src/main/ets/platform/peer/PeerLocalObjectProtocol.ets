// PeerLocalObjectProtocol — 附近设备对象扫描 TaskPool 的消息契约。
//
// 协议文件只包含可序列化数据结构，不导入任务入口或平台 UI 模块。

export interface PeerScanObject {
  path: string
  contentHash: string
  modifiedAtMs: number
  deleted: boolean
  deviceId: string
}
