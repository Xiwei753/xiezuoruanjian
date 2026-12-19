// PeerSyncTransport — 附近设备同步的控制消息与对象文件通道。
//
// AbilityConnectionManager 的文本消息仍用于会话协商、清单通知、读取请求和 ACK，
// 但对象正文不再切成 384 字节文本帧。对象通过 PeerDfsFileChannel 写入分布式文件
// 系统，控制消息只携带传输文件相对路径和版本元数据。

import { PeerDfsFileChannel } from './PeerDfsFileChannel'
import { PeerCrypto } from './PeerCrypto'

const PROTOCOL_VERSION: number = 1
// AbilityConnectionManager 对第三方文本消息的上限约 1KB；控制消息留出 JSON 余量。
const MAX_FRAME_BYTES: number = 960

export type PeerMessageType =
  'hello' | 'manifest' | 'read' | 'writeEnd' | 'delete' | 'ack' | 'error'

export interface PeerWireMessage {
  version: number
  type: PeerMessageType
  requestId: string
  // 本次连接的发送端；ownerDeviceId 才是对象清单里的真实写入者。
  sourceDevice?: string
  // 发送端的设备管理 networkId；DFS 建链需要它而不是应用内 device_id。
  sourceNetworkId?: string
  targetDevice?: string
  ownerDeviceId?: string
  dataRootId?: string
  path?: string
  contentHash?: string
  versionToken?: string
  modifiedAtMs?: number
  deleted?: boolean
  // 分布式文件系统中的相对路径，由 PeerDfsFileChannel 产生和校验。
  transferFile?: string
  payload?: string
  message?: string
}

export interface PeerTransportPort {
  sendText(message: string): Promise<boolean>
}

export interface PeerTransportListener {
  onMessage: (message: PeerWireMessage) => void
  onMalformed: (reason: string) => void
}

export class PeerSyncTransport {
  private port: PeerTransportPort
  private fileChannel: PeerDfsFileChannel
  private listener: PeerTransportListener
  private outgoingPayloads: Map<string, string> = new Map<string, string>()
  private seenRequests: Set<string> = new Set<string>()

  constructor(port: PeerTransportPort, fileChannel: PeerDfsFileChannel,
    listener: PeerTransportListener) {
    this.port = port
    this.fileChannel = fileChannel
    this.listener = listener
  }

  async send(message: PeerWireMessage): Promise<boolean> {
    const frame: PeerWireMessage = message
    frame.version = PROTOCOL_VERSION
    const encoded: string = JSON.stringify(frame)
    if (PeerCrypto.utf8Encode(encoded).length > MAX_FRAME_BYTES) {
      this.listener.onMalformed('text frame exceeds nearby message limit')
      return false
    }
    return this.port.sendText(encoded)
  }

  // 对象正文写入本机分布式文件目录，控制消息只通知对端读取该文件。
  async sendObject(
    path: string,
    content: Uint8Array,
    versionToken: string,
    requestId: string,
    sourceDevice: string,
    targetDevice: string,
    modifiedAtMs: number = Date.now(),
    deleted: boolean = false,
    ownerDeviceId: string = sourceDevice
  ): Promise<boolean> {
    const transferFile: string | null = await this.fileChannel.writePayload(requestId, content)
    if (transferFile === null) {
      return false
    }
    const contentHash: string = PeerCrypto.sha256Hex(content)
    const finish: PeerWireMessage = {
      version: PROTOCOL_VERSION,
      type: 'writeEnd',
      requestId: requestId,
      path: path,
      contentHash: contentHash,
      versionToken: versionToken,
      modifiedAtMs: modifiedAtMs,
      deleted: deleted,
      transferFile: transferFile,
      sourceDevice: sourceDevice,
      targetDevice: targetDevice,
      ownerDeviceId: ownerDeviceId
    }
    if (!await this.send(finish)) {
      await this.fileChannel.removePayload(transferFile)
      return false
    }
    this.outgoingPayloads.set(requestId, transferFile)
    return true
  }

  async readObjectPayload(transferFile: string | undefined): Promise<Uint8Array | null> {
    if (transferFile === undefined) {
      return null
    }
    return this.fileChannel.readPayload(transferFile)
  }

  async releaseObjectPayload(requestId: string): Promise<void> {
    const transferFile: string | undefined = this.outgoingPayloads.get(requestId)
    if (transferFile === undefined) {
      return
    }
    this.outgoingPayloads.delete(requestId)
    await this.fileChannel.removePayload(transferFile)
  }

  setRemoteNetworkId(networkId: string): void {
    this.fileChannel.setRemoteNetworkId(networkId)
  }

  close(): void {
    this.outgoingPayloads.clear()
    this.fileChannel.close()
  }

  receive(raw: string): void {
    let message: PeerWireMessage
    try {
      message = JSON.parse(raw) as PeerWireMessage
    } catch (_e) {
      this.listener.onMalformed('invalid json')
      return
    }
    if (message.version !== PROTOCOL_VERSION || message.requestId === undefined) {
      this.listener.onMalformed('unsupported protocol version')
      return
    }
    this.listener.onMessage(message)
  }

  markAck(requestId: string): void {
    this.seenRequests.add(requestId)
  }

  isDuplicate(requestId: string): boolean {
    return this.seenRequests.has(requestId)
  }

  rememberRequest(requestId: string): void {
    this.seenRequests.add(requestId)
  }
}
