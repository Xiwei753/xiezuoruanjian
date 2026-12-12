// Copied into the pinned AGC action's src directory by the publish workflow.
import * as core from '@actions/core'
import { createReadStream, statSync } from 'node:fs'
import { request as httpRequest } from 'node:http'
import { request as httpsRequest } from 'node:https'
import type { Socket } from 'node:net'
import type { CommonUrlInfo } from './types'

const limits = { idleMs: 90_000, totalMs: 8 * 60_000, progressMs: 15_000 }
const transientErrors = new Set([
  'ECONNABORTED', 'ECONNREFUSED', 'ECONNRESET', 'EAI_AGAIN', 'EHOSTUNREACH',
  'ENETUNREACH', 'EPIPE', 'ETIMEDOUT',
])

class UploadFailure extends Error {
  constructor(message: string, readonly retryable: boolean) {
    super(message)
  }
}

export async function uploadWithRetry(
  filePath: string,
  freshUrl: () => Promise<CommonUrlInfo>,
  options = limits,
): Promise<CommonUrlInfo> {
  const size = statSync(filePath).size
  for (let attempt = 1; ; attempt++) {
    core.info(`AGC upload attempt ${attempt}/3 (${size} bytes)`)
    const info = await freshUrl()
    try {
      await putFile(info, filePath, size, options)
      return info
    } catch (error) {
      if (!(error instanceof UploadFailure) || !error.retryable || attempt === 3) {
        throw error
      }
      core.warning(`${error.message}; retrying with a fresh upload URL`)
    }
  }
}

function putFile(
  info: CommonUrlInfo, filePath: string, size: number, options: typeof limits,
): Promise<void> {
  return new Promise((resolve, reject) => {
    const url = new URL(info.url)
    const request = url.protocol === 'https:' ? httpsRequest : httpRequest
    const headers = Object.fromEntries(
      Object.entries(info.headers).map(([key, value]) => [key.toLowerCase(), value]),
    )
    headers['content-length'] = String(size)
    let socket: Socket | undefined
    let initialBytes = 0
    let response: number | undefined
    let done = false
    const req = request(url, { method: info.method || 'PUT', headers, agent: false }, res => {
      response = res.statusCode
      if (!response || response < 200 || response >= 300) {
        finish(new UploadFailure(
          `AGC upload returned HTTP ${response ?? 'unknown'}`,
          response === 408 || response === 429 || (response !== undefined && response >= 500),
        ))
        return
      }
      res.once('aborted', () => finish(new UploadFailure('AGC upload receipt was interrupted', true)))
      res.once('error', transportError)
      res.once('end', () => {
        core.info(`AGC confirmed upload (HTTP ${response})`)
        finish()
      })
      res.resume()
    })
    const source = createReadStream(filePath)
    const stage = () => response ? 'reading receipt'
      : req.writableFinished ? 'waiting for receipt'
        : socket?.connecting !== false ? 'connecting' : 'sending package'
    const deadline = setTimeout(() => {
      finish(new UploadFailure(`AGC upload exceeded ${options.totalMs / 1000}s (${stage()})`, true))
    }, options.totalMs)
    const progress = setInterval(() => {
      const sent = socket ? socket.bytesWritten - initialBytes : 0
      core.info(`AGC upload: ${stage()}, socket bytes written (including headers): ${sent}`)
    }, options.progressMs)

    function finish(error?: Error) {
      if (done) return
      done = true
      clearTimeout(deadline)
      clearInterval(progress)
      source.destroy()
      if (error) {
        req.destroy()
        reject(error)
      } else {
        resolve()
      }
    }

    function transportError(error: NodeJS.ErrnoException) {
      const code = error.code ?? 'UNKNOWN'
      finish(new UploadFailure(`AGC upload transport error ${code} (${stage()})`, transientErrors.has(code)))
    }

    req.on('socket', (value: Socket) => {
      socket = value
      initialBytes = value.bytesWritten
    })
    req.on('error', transportError)
    req.setTimeout(options.idleMs, () => {
      finish(new UploadFailure(`AGC upload idle for ${options.idleMs / 1000}s (${stage()})`, true))
    })
    source.on('error', error => finish(new UploadFailure(
      `Cannot read AGC upload source: ${(error as NodeJS.ErrnoException).code ?? 'UNKNOWN'}`, false,
    )))
    source.pipe(req)
  })
}
