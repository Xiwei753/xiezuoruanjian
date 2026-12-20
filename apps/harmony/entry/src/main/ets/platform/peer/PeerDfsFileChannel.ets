// PeerDfsFileChannel — 附近设备同步的文件数据通道。
//
// 对象和清单正文走分布式文件系统（context.distributedFilesDir），不再把大文件
// 切成 384 字节文本帧。控制消息继续走 AbilityConnectionManager 文本消息。
//
// 同应用安装在两台设备、可信组网并授予 DISTRIBUTED_DATASYNC 后：
// - 发送端把对象写入自己的 distributedFilesDir/peer-sync/<本机设备ID>/<requestId 哈希>.bin；
// - 接收端对远端 networkId 调用 fileIo.connectDfs()，然后从自己视图中同一相对路径读取；
// - 发送端收到 ACK 后删除自己写入的临时文件，接收端不删除远端文件；
// - 关闭会话时只清理本机目录，不触碰 .remote_share 或对端设备文件。

import { fileIo as fs } from '@kit.CoreFileKit'
import { PeerCrypto } from './PeerCrypto'

const SYNC_DIRECTORY: string = 'peer-sync'
const READ_CHUNK_BYTES: number = 64 * 1024
const READ_RETRY_COUNT: number = 50
const READ_RETRY_DELAY_MS: number = 100
const CONNECT_RETRY_COUNT: number = 5
const CONNECT_RETRY_DELAY_MS: number = 200
const RELATIVE_PAYLOAD_PATTERN: RegExp =
  /^peer-sync\/[A-Za-z0-9_-]+\/[0-9a-f]{64}\.bin$/

export class PeerDfsFileChannel {
  private root: string
  private localDeviceId: string
  private remoteNetworkId: string
  private connected: boolean = false
  private connecting: Promise<boolean> | null = null

  constructor(root: string, localDeviceId: string, remoteNetworkId: string) {
    this.root = root
    this.localDeviceId = localDeviceId
    this.remoteNetworkId = remoteNetworkId
  }

  setRemoteNetworkId(networkId: string): void {
    if (networkId.length === 0 || networkId === this.remoteNetworkId) {
      return
    }
    this.remoteNetworkId = networkId
    this.connected = false
  }

  async writePayload(requestId: string, bytes: Uint8Array): Promise<string | null> {
    if (this.root.length === 0 || requestId.length === 0) {
      return null
    }
    const relativePath: string = this.relativePath(this.localDeviceId, requestId)
    const directory: string = `${this.root}/${SYNC_DIRECTORY}/${this.safeSegment(this.localDeviceId)}`
    const fullPath: string = `${this.root}/${relativePath}`
    try {
      fs.mkdirSync(directory, true)
      const file: fs.File = fs.openSync(fullPath,
        fs.OpenMode.READ_WRITE | fs.OpenMode.CREATE | fs.OpenMode.TRUNC)
      try {
        if (bytes.byteLength > 0) {
          const raw: ArrayBuffer =
            bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) as ArrayBuffer
          let written: number = 0
          while (written < raw.byteLength) {
            const count: number = fs.writeSync(file.fd, raw.slice(written), { offset: written })
            if (count <= 0) {
              return null
            }
            written += count
          }
        }
      } finally {
        fs.closeSync(file.fd)
      }
      return relativePath
    } catch (_e) {
      return null
    }
  }

  async readPayload(relativePath: string): Promise<Uint8Array | null> {
    if (!RELATIVE_PAYLOAD_PATTERN.test(relativePath) || this.root.length === 0) {
      return null
    }
    if (!await this.connect()) {
      return null
    }
    const fullPath: string = `${this.root}/${relativePath}`
    for (let attempt: number = 0; attempt < READ_RETRY_COUNT; attempt++) {
      if (fs.accessSync(fullPath)) {
        const content: Uint8Array | null = this.readFile(fullPath)
        if (content !== null) {
          return content
        }
      }
      await this.sleep(READ_RETRY_DELAY_MS)
    }
    return null
  }

  async removePayload(relativePath: string): Promise<void> {
    if (!RELATIVE_PAYLOAD_PATTERN.test(relativePath) || this.root.length === 0) {
      return
    }
    try {
      const fullPath: string = `${this.root}/${relativePath}`
      if (fs.accessSync(fullPath)) {
        fs.unlinkSync(fullPath)
      }
    } catch (_e) {
      // 清理失败不影响已经确认的对象；下次会话继续按唯一路径覆盖。
    }
  }

  close(): void {
    this.connected = false
    void this.cleanupAndDisconnect()
  }

  private async cleanupAndDisconnect(): Promise<void> {
    await this.clearOwnPayloads()
    if (this.remoteNetworkId.length === 0) {
      return
    }
    try {
      await fs.disconnectDfs(this.remoteNetworkId)
    } catch (_e) {
      // 未建链或链路已经由系统断开时忽略。
    }
  }

  private async clearOwnPayloads(): Promise<void> {
    if (this.root.length === 0) {
      return
    }
    const directory: string = `${this.root}/${SYNC_DIRECTORY}/${this.safeSegment(this.localDeviceId)}`
    try {
      if (!fs.accessSync(directory)) {
        return
      }
      const files: string[] = fs.listFileSync(directory)
      for (const name of files) {
        try {
          fs.unlinkSync(`${directory}/${name}`)
        } catch (_e) {
          // 本机临时文件被系统清理时忽略。
        }
      }
      try {
        fs.rmdirSync(directory)
      } catch (_e) {
        // 目录非空或已被删除时忽略。
      }
    } catch (_e) {
      // 清理失败不阻断会话关闭。
    }
  }

  private async connect(): Promise<boolean> {
    if (this.connected) {
      return true
    }
    if (this.connecting !== null) {
      return this.connecting
    }
    if (this.remoteNetworkId.length === 0) {
      return false
    }
    const pending: Promise<boolean> = this.connectWithRetry()
    this.connecting = pending
    try {
      return await pending
    } finally {
      this.connecting = null
    }
  }

  private async connectWithRetry(): Promise<boolean> {
    for (let attempt: number = 0; attempt < CONNECT_RETRY_COUNT; attempt++) {
      if (await this.openConnection()) {
        return true
      }
      await this.sleep(CONNECT_RETRY_DELAY_MS)
    }
    return false
  }

  private async openConnection(): Promise<boolean> {
    try {
      const listeners: fs.DfsListeners = {
        onStatus: (_networkId: string, _status: number): void => {
          this.connected = false
        }
      }
      await fs.connectDfs(this.remoteNetworkId, listeners)
      this.connected = true
      return true
    } catch (_e) {
      this.connected = false
      return false
    }
  }

  private readFile(fullPath: string): Uint8Array | null {
    let file: fs.File | null = null
    try {
      file = fs.openSync(fullPath, fs.OpenMode.READ_ONLY)
      const size: number = fs.statSync(fullPath).size
      if (size === 0) {
        return new Uint8Array(0)
      }
      const payload: Uint8Array = new Uint8Array(size)
      const chunk: ArrayBuffer = new ArrayBuffer(Math.min(size, READ_CHUNK_BYTES))
      const chunkBytes: Uint8Array = new Uint8Array(chunk)
      let offset: number = 0
      while (offset < size) {
        const count: number = fs.readSync(file.fd, chunk,
          { offset: offset, length: Math.min(chunk.byteLength, size - offset) })
        if (count <= 0) {
          return null
        }
        // readSync 写入传入的缓冲区；只将实际读到的字节复制到返回值。
        payload.set(chunkBytes.subarray(0, count), offset)
        offset += count
      }
      return payload
    } catch (_e) {
      return null
    } finally {
      if (file !== null) {
        try {
          fs.closeSync(file.fd)
        } catch (_e) {
          // 文件已由系统回收时忽略。
        }
      }
    }
  }

  private relativePath(localDeviceId: string, requestId: string): string {
    const hash: string = PeerCrypto.sha256Hex(PeerCrypto.utf8Encode(requestId))
    return `${SYNC_DIRECTORY}/${this.safeSegment(localDeviceId)}/${hash}.bin`
  }

  private safeSegment(value: string): string {
    return value.replace(/[^A-Za-z0-9_-]/g, '_')
  }

  private sleep(milliseconds: number): Promise<void> {
    return new Promise<void>((resolve: () => void): void => {
      setTimeout(resolve, milliseconds)
    })
  }
}
