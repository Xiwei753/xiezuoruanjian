package com.xiwei.sujian.feature.sync.data

import com.xiwei.sujian.core.interop.app.WriterAppServiceHolder
import com.xiwei.sujian.feature.starmap.data.interop.StarMapBridge
import com.xiwei.sujian.feature.sync.data.model.SyncResult
import com.xiwei.sujian.feature.sync.data.model.SyncStatus
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Test
import java.util.concurrent.atomic.AtomicInteger

/**
 * #600 评论 #7: AppSyncDataBarrier.reloadAfterSync 正反测试.
 *
 * - 正面: downloadedFiles 包含 starmaps 前缀 -> 星图缓存回调被调用
 * - 删除路径: localDeletes/remoteDeletes 包含 starmaps 前缀 -> 回调被调用
 * - Issue #1005: 旧 themes/palettes 路径不触发任何回调
 * - 反面: 不包含上述前缀 / 空结果 -> 回调不被调用
 */
class AppSyncDataBarrierTest {
    // reloadAfterSync 不使用 starmapBridge, 传入不会触发 native 库初始化的实例.
    // WriterAppServiceHolder.service 是 lazy 的, 构造时不初始化.
    private val starmapBridge: StarMapBridge =
        StarMapBridge(
            WriterAppServiceHolder(
                appDataRoot = "/tmp/sujian-test-app-data",
                projectsRoot = "/tmp/sujian-test-projects",
            ),
        )

    private fun makeBarrier(starmapCalls: AtomicInteger): AppSyncDataBarrier =
        AppSyncDataBarrier(
            starmapBridge = starmapBridge,
            invalidateStarmapCache = { starmapCalls.incrementAndGet() },
        )

    private fun syncResult(
        downloaded: List<String> = emptyList(),
        localDeletes: List<String> = emptyList(),
        remoteDeletes: List<String> = emptyList(),
    ): SyncResult =
        SyncResult(
            status = SyncStatus.Success,
            downloadedFiles = downloaded,
            localDeletes = localDeletes,
            remoteDeletes = remoteDeletes,
        )

    // === 正面测试: downloadedFiles ===

    @Test
    fun downloadedStarmapPath_invokesInvalidateStarmapCache() =
        runTest {
            val starmapCalls = AtomicInteger(0)
            val barrier = makeBarrier(starmapCalls)

            barrier.reloadAfterSync(syncResult(downloaded = listOf("starmaps/foo.json")))

            assertEquals(1, starmapCalls.get())
        }

    @Test
    fun downloadedLegacyPalettePath_isIgnored() =
        runTest {
            val starmapCalls = AtomicInteger(0)
            val barrier = makeBarrier(starmapCalls)

            barrier.reloadAfterSync(syncResult(downloaded = listOf("themes/palettes/x.json")))

            assertEquals(0, starmapCalls.get())
        }

    // === 删除路径测试: localDeletes / remoteDeletes ===

    @Test
    fun remoteDeletedStarmapPath_invokesInvalidateStarmapCache() =
        runTest {
            val starmapCalls = AtomicInteger(0)
            val barrier = makeBarrier(starmapCalls)

            barrier.reloadAfterSync(syncResult(remoteDeletes = listOf("starmaps/foo.json")))

            assertEquals(1, starmapCalls.get())
        }

    @Test
    fun remoteDeletedLegacyPalettePath_isIgnored() =
        runTest {
            val starmapCalls = AtomicInteger(0)
            val barrier = makeBarrier(starmapCalls)

            barrier.reloadAfterSync(syncResult(remoteDeletes = listOf("themes/palettes/x.json")))

            assertEquals(0, starmapCalls.get())
        }

    // === 反面测试 ===

    @Test
    fun unrelatedDownloadedPath_invokesNoCallbacks() =
        runTest {
            val starmapCalls = AtomicInteger(0)
            val barrier = makeBarrier(starmapCalls)

            barrier.reloadAfterSync(
                syncResult(downloaded = listOf("projects/foo/chapters/1.md", "README.md")),
            )

            assertEquals(0, starmapCalls.get())
        }

    @Test
    fun emptyResult_invokesNoCallbacks() =
        runTest {
            val starmapCalls = AtomicInteger(0)
            val barrier = makeBarrier(starmapCalls)

            barrier.reloadAfterSync(syncResult())

            assertEquals(0, starmapCalls.get())
        }

    @Test
    fun unrelatedDeletedPath_invokesNoCallbacks() =
        runTest {
            val starmapCalls = AtomicInteger(0)
            val barrier = makeBarrier(starmapCalls)

            barrier.reloadAfterSync(
                syncResult(
                    localDeletes = listOf("projects/foo/chapters/1.md"),
                    remoteDeletes = listOf("docs/old.md"),
                ),
            )

            assertEquals(0, starmapCalls.get())
        }
}
