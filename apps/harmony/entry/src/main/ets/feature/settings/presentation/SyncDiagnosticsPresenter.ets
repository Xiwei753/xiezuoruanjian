import { SyncDiagnosticsResult } from '../../../corebridge/dto/SyncDtos'
import { MessageKeyMapper } from '../../../ui/i18n/MessageKeyMapper'

// 诊断数据仍保留在原结果中；这里只产生用户可读的状态和建议。
export class SyncDiagnosticsPresenter {
  static networkStatus(result: SyncDiagnosticsResult): string {
    if (result.success || result.networkOk) {
      return '已连通'
    }
    if (result.networkStatus === 'failed_no_internet_permission') {
      return '无网络权限'
    }
    if (result.errorCategory === 'git_runtime_init' || result.errorCategory === 'local_git_cache'
      || result.errorCategory === 'git_remote_config') {
      return '未检查'
    }
    if (result.networkStatus === 'failed' || result.networkStatus === 'unreachable') {
      return '未能连接'
    }
    return '未检查'
  }

  static authStatus(result: SyncDiagnosticsResult): string {
    if (result.success || result.networkOk) {
      if (result.authStatus === 'anonymous') {
        return '无需登录'
      }
      if (result.success || (result.authOk && result.authStatus === 'ok')) {
        return '已通过'
      }
      if (result.authStatus === 'failed') {
        return '未通过'
      }
      // Git HTTPS 的 checked 表示未收到认证错误，不代表已经单独验证凭据。
      if (result.authStatus === 'checked') {
        return '未单独验证'
      }
    }
    return '未检查'
  }

  static repositoryStatus(result: SyncDiagnosticsResult): string {
    if (result.success || result.remoteOk) {
      return '可访问'
    }
    return result.networkOk && result.authOk ? '未能访问' : '未检查'
  }

  static summary(context: Context, result: SyncDiagnosticsResult): string {
    if (result.success) {
      return '诊断通过，已连接到同步仓库。'
    }
    switch (result.errorCategory) {
      case 'missing_permission':
        return '无法使用网络，请检查素笺的网络权限。'
      case 'repository_unconfigured':
      case 'empty_url':
        return '请先填写同步仓库地址。'
      case 'invalid_url':
      case 'ssh_not_recommended':
        return '请填写有效的 HTTPS 仓库地址。'
      case 'git_remote_config':
        return '无法使用当前同步配置，请检查仓库地址和分支名称。'
      case 'token_missing':
        return '请为需要认证的仓库填写访问令牌。'
      case 'tls_ca_unavailable':
      case 'tls_certificate_invalid':
        return '无法验证仓库的 HTTPS 证书，请检查设备时间和仓库地址。'
      case 'git_runtime_init':
      case 'local_git_cache':
        return '无法准备本地同步数据，请检查设备存储后重试。'
      case 'not_found':
        return '找不到同步仓库或分支，请检查地址、分支名称和访问权限。'
      case 'network_probe_failed':
        return context.resourceManager.getStringSync($r('app.string.sync_result_network_failed').id)
    }
    const reason: string | undefined =
      MessageKeyMapper.resolveSyncErrorCategory(context, result.errorCategory, undefined)
    if (reason !== undefined) {
      return reason
    }
    if (result.networkOk && !result.authOk) {
      return context.resourceManager.getStringSync($r('app.string.sync_result_auth_failed').id)
    }
    if (result.networkOk && result.authOk && !result.remoteOk) {
      return '无法访问同步仓库，请检查仓库地址、分支与访问权限。'
    }
    return '未能完成同步诊断，请检查同步设置后重试。'
  }
}
