export interface ProofDeviceBranch {
  deviceId: string
  platform?: string
  deviceClass?: string
}

function deviceKind(branch: ProofDeviceBranch): string {
  let platform: string = ''
  switch (branch.platform) {
    case 'desktop': platform = 'Linux'; break
    case 'windows': platform = 'Windows'; break
    case 'harmony': platform = '鸿蒙'; break
    case 'android': platform = 'Android'; break
    case 'apple': platform = '苹果'; break
  }
  let kind: string = ''
  switch (branch.deviceClass) {
    case 'phone': kind = '手机'; break
    case 'tablet': kind = '平板'; break
    case 'desktop': kind = '电脑'; break
  }
  if (!platform || !kind) return platform || kind || '设备'
  const separator = branch.platform === 'harmony' || branch.platform === 'apple' ? '' : ' '
  return platform + separator + kind
}

export function proofDeviceLabel(
  branches: ProofDeviceBranch[], eventDeviceId: string, names?: Record<string, string>
): string {
  const name = names === undefined ? undefined : names[eventDeviceId]
  if (typeof name === 'string' && name.length > 0) return name
  const branch = branches.find((item: ProofDeviceBranch): boolean => item.deviceId === eventDeviceId)
  return branch === undefined ? '未知设备' : deviceKind(branch)
}

function editSource(source: string): string {
  switch (source) {
    case 'human_typed': return '键盘输入'
    case 'pasted': return '粘贴'
    case 'deleted': return '删除'
    case 'ai_inserted': return 'AI 插入'
    case 'sync_remote': return '远程同步'
    default: return '未知'
  }
}

function formatTime(ms: number): string {
  if (ms <= 0) return ''
  const date = new Date(ms)
  const month = String(date.getMonth() + 1).padStart(2, '0')
  const day = String(date.getDate()).padStart(2, '0')
  const hours = String(date.getHours()).padStart(2, '0')
  const minutes = String(date.getMinutes()).padStart(2, '0')
  const seconds = String(date.getSeconds()).padStart(2, '0')
  const millis = String(date.getMilliseconds()).padStart(3, '0')
  const offset = -date.getTimezoneOffset()
  const zoneHours = String(Math.floor(Math.abs(offset) / 60)).padStart(2, '0')
  const zoneMinutes = String(Math.abs(offset) % 60).padStart(2, '0')
  const sign = offset >= 0 ? '+' : '-'
  return `${date.getFullYear()}-${month}-${day} ${hours}:${minutes}:${seconds}.${millis} UTC${sign}${zoneHours}:${zoneMinutes}`
}

export function proofFrameMetadata(eventId: string, source: string, timestampMs: number, deviceName: string): string {
  const stamp = formatTime(timestampMs)
  if (eventId) {
    return `来源：${editSource(source)} · ${deviceName} · ${stamp ? '发生时间 ' + stamp : '事件时间未知'}`
  }
  return stamp ? `正文检查点 · 记录时间 ${stamp}` : '起始正文'
}
