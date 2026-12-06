export interface ProofDeviceBranch {
  deviceId: string
  platform?: string
  deviceClass?: string
}

export interface ProofDeviceOption {
  deviceId: string
  label: string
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

export function proofDeviceOptions(
  branches: ProofDeviceBranch[], selectedDeviceId: string, aliases?: Record<string, string>
): ProofDeviceOption[] {
  const devices = branches.filter((branch: ProofDeviceBranch): boolean => branch.deviceId.length > 0)
  if (selectedDeviceId && !devices.some((branch: ProofDeviceBranch): boolean =>
    branch.deviceId === selectedDeviceId)) {
    devices.push({ deviceId: selectedDeviceId })
  }
  const names = devices.map((branch: ProofDeviceBranch): string => {
    const alias = aliases === undefined ? undefined : aliases[branch.deviceId]
    return typeof alias === 'string' && alias.length > 0 ? alias : deviceKind(branch)
  })
  return devices.map((branch: ProofDeviceBranch, index: number): ProofDeviceOption => {
    const name = names[index]
    if (name !== '设备' && !names.some((other: string, j: number): boolean => j !== index && other === name)) {
      return { deviceId: branch.deviceId, label: name }
    }
    let length = 6
    while (length < branch.deviceId.length && devices.some((candidate: ProofDeviceBranch, j: number): boolean =>
      j !== index && names[j] === name && candidate.deviceId.slice(-length) === branch.deviceId.slice(-length))) {
      length++
    }
    return { deviceId: branch.deviceId, label: `${name} · ${branch.deviceId.slice(-length)}` }
  })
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

export function proofFrameMetadata(eventId: string, source: string, timestampMs: number): string {
  const stamp = formatTime(timestampMs)
  if (eventId) {
    return `来源：${editSource(source)} · ${stamp ? '发生时间 ' + stamp : '事件时间未知'}`
  }
  return stamp ? `正文检查点 · 记录时间 ${stamp}` : '起始正文'
}
