/** Keep bridge diagnostics internal; the panel shows an actionable message. */
export function correctionFailureMessage(errorCode: string | undefined, fallback: string,
  detail: string = ''): string {
  switch (errorCode) {
    case 'STALE_REVISION':
      return '正文已变化，请重新校对后再试'
    case 'NO_SESSION':
      return '当前章节已关闭，请重新打开后再试'
    case 'CORRECTION_ERROR':
      if (detail.indexOf('does not match the active chapter session') >= 0) {
        return '当前编辑会话与章节不一致，请重新打开章节后再试'
      }
      return fallback
    default:
      return fallback
  }
}
