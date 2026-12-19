// PeerPathRules — 附近设备同步对象路径规则（Issue #988）。
//
// 规则同时被 ArkUI 线程与对象扫描 Worker 使用，不能依赖平台 UI 或 Core 桥接。

import { PeerStarMapMerge } from './PeerStarMapMerge'

// 用户正文：不能按 mtime 直接跳过来自附近设备的版本，必须进入三路保护。
export function isPeerDocumentPath(path: string): boolean {
  return path.endsWith('/chapter.md')
}

// 注解的五类独立记录；和 Core 同步白名单使用相同的目录及 ID 约束。
export function isPeerAnnotationPath(path: string): boolean {
  return /^(?:app|projects\/[^/]+)\/annotations\/(?:tags|bindings|entries|anchors|links)\/[A-Za-z0-9_-]+\.json$/.test(path)
}

// 星图索引 / GraphMeta：必须按稳定 ID 合并，不能整文件 LWW。
export function isPeerStarMapSemanticPath(path: string): boolean {
  return PeerStarMapMerge.isSemanticPath(path)
}

// 星图节点/边/嵌入等对象文件：按对象 ID 独立存在，双方都改时保留本机并记录冲突。
export function isPeerStarMapObjectPath(path: string): boolean {
  return path.startsWith('app/starmaps/') && !isPeerStarMapSemanticPath(path) &&
    !path.endsWith('/manifest.sync.json')
}
