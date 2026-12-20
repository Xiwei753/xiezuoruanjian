#!/usr/bin/env bash
# sujian-launcher.sh — 素笺写作 Linux 启动器（打包/脚本层）
#
# Issue #803 评论 5904340835：解决"Rust main() 都没进去"的失败诊断。
# 真实 ELF（/usr/libexec/sujian/sujian-linux-qt）的 stdout/stderr 会被
# 镜像到 ~/.sujianxiezuo/diagnostics/startup/ 下的本次启动日志，即使
# 二进制因为缺动态库、Qt platform plugin、ELF loader 等问题在 main()
# 前就退出，错误仍然会留在日志里。
#
# 本脚本自身不解析业务状态，只负责：创建诊断目录、镜像输出、记录退出码。
set -euo pipefail

# 启动前只按进程名检查是否已有素笺在运行；发现后直接退出，不触碰、不结束已有进程。
existing_pid=""
for comm_file in /proc/[0-9]*/comm; do
    [ -r "$comm_file" ] || continue
    IFS= read -r process_comm < "$comm_file" 2>/dev/null || continue
    if [ "$process_comm" = "sujian-linux-qt" ]; then
        process_pid="${comm_file#/proc/}"
        process_pid="${process_pid%/comm}"
        if [ "$process_pid" != "$$" ]; then
            existing_pid="$process_pid"
            break
        fi
    fi
done
if [ -n "$existing_pid" ]; then
    message="检测到素笺已经在运行（进程名 sujian-linux-qt，PID ${existing_pid}），请先关闭已有窗口后再启动。"
    echo "[sujian-launcher] $message" >&2
    if [ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]; then
        if command -v kdialog >/dev/null 2>&1; then
            kdialog --title "素笺正在运行" --error "$message" >/dev/null 2>&1 || true
        elif command -v zenity >/dev/null 2>&1; then
            zenity --error --title "素笺正在运行" --text="$message" >/dev/null 2>&1 || true
        elif command -v notify-send >/dev/null 2>&1; then
            notify-send "素笺正在运行" "$message" >/dev/null 2>&1 || true
        fi
    fi
    exit 1
fi

LAUNCHER_VERSION="1.0"

# Issue #900：界面全面采用 KDE 官方组件体系，控件风格默认用纯 Qt Quick 的
# Breeze 样式（org.kde.breeze）。仅在用户未显式指定时给默认值，不覆盖用户
# 选择，也不强制任何其它样式。若目标系统未安装 qqc2-breeze-style，Qt 会
# 回退到系统默认风格，不影响启动。
: "${QT_QUICK_CONTROLS_STYLE:=org.kde.breeze}"
export QT_QUICK_CONTROLS_STYLE

# --- 解析 HOME（不硬编码 /home/<name>）---
HOME_DIR="${HOME:-}"
if [ -z "$HOME_DIR" ]; then
    HOME_DIR="$(getent passwd "$(id -u)" 2>/dev/null | cut -d: -f6 || true)"
fi
if [ -z "$HOME_DIR" ]; then
    echo "[sujian-launcher] ERROR: cannot determine HOME directory" >&2
    exit 1
fi

# --- 诊断目录结构 ---
DIAG_DIR="$HOME_DIR/.sujianxiezuo/diagnostics"
STARTUP_DIR="$DIAG_DIR/startup"
HISTORY_DIR="$STARTUP_DIR/history"
mkdir -p "$HISTORY_DIR" "$DIAG_DIR/crash" "$DIAG_DIR/runtime" "$DIAG_DIR/exports"


# --- 给用户看的目录说明：打开 ~/.sujianxiezuo 就能知道该拿哪个文件 ---
# 这个文件只做说明，不参与程序运行；写失败不能阻止应用启动。
{
    cat <<'EOF'
素笺写作 Linux 支持目录说明

如果软件打不开，不用一个个翻文件。按下面顺序找：

1. diagnostics/startup/latest.log
   最近一次启动记录。软件打不开时，优先把这个文件发给开发者。
   如果程序还卡在后台没有退出，这个文件可能还没有写完。

2. diagnostics/startup/last_failed.log
   最近一次“已经确认启动失败”的记录。这个文件存在时，和 latest.log 一起发。

3. diagnostics/crash/
   崩溃记录。里面如果有和刚才启动时间接近的文件，也一起发。

其他目录：
- diagnostics/startup/history/：过去每一次启动的历史记录，一般不用自己翻。
- diagnostics/runtime/：软件成功运行以后产生的运行日志。
- diagnostics/exports/：在软件里点“导出诊断”后生成的诊断包。
- diagnostics/startup/last_failed.pending：程序内部临时标记，不用管，也不用发。

最简单的做法：
软件打不开 -> 先发 diagnostics/startup/latest.log；
如果有 last_failed.log 或刚生成的 crash 文件，再一起发。
EOF
} > "$HOME_DIR/.sujianxiezuo/说明.txt" 2>/dev/null || true

# --- 本次启动日志文件名 ---
TIMESTAMP="$(date +%Y%m%d-%H%M%S)"
PID="$$"
LOG_FILE="$HISTORY_DIR/startup-${TIMESTAMP}-${PID}.log"
LATEST_LOG="$STARTUP_DIR/latest.log"

# --- 真实二进制路径（允许开发时通过环境变量覆盖）---
# AppImage 的 AppDir 不在 /usr 下；优先使用随包布局，RPM 仍走系统路径。
APPDIR="${APPDIR:-}"
if [ -n "${SUJIAN_REAL_BINARY:-}" ]; then
    REAL_BINARY="$SUJIAN_REAL_BINARY"
elif [ -n "${APPDIR:-}" ] && [ -x "$APPDIR/usr/libexec/sujian/sujian-linux-qt" ]; then
    REAL_BINARY="$APPDIR/usr/libexec/sujian/sujian-linux-qt"
elif [ -n "${APPDIR:-}" ] && [ -x "$APPDIR/usr/bin/sujian-linux-qt" ]; then
    REAL_BINARY="$APPDIR/usr/bin/sujian-linux-qt"
else
    REAL_BINARY="/usr/libexec/sujian/sujian-linux-qt"
fi
IS_APPIMAGE="no"
[ -n "${APPIMAGE:-}" ] && IS_APPIMAGE="yes"

# AppImage 入口会先 source linuxdeploy 的 Qt hook；这里再补一层兜底，
# 保证直接执行 AppDir 内 launcher 时也能找到包内库、插件与 QML 模块。
# RPM 没有 APPDIR，不注入任何 AppDir 路径。
if [ -n "${APPDIR:-}" ]; then
    for libdir in \
        "$APPDIR/usr/lib" \
        "$APPDIR/usr/lib64" \
        "$APPDIR/usr/lib/x86_64-linux-gnu" \
        "$APPDIR/usr/lib/aarch64-linux-gnu"; do
        [ -d "$libdir" ] || continue
        case ":${LD_LIBRARY_PATH:-}:" in
            *":$libdir:"*) ;;
            *) export LD_LIBRARY_PATH="$libdir${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" ;;
        esac
    done
    if [ -z "${QT_PLUGIN_PATH:-}" ]; then
        export QT_PLUGIN_PATH="$APPDIR/usr/plugins"
    fi
    if [ -z "${QML2_IMPORT_PATH:-}" ]; then
        export QML2_IMPORT_PATH="$APPDIR/usr/qml"
    fi
    if [ -z "${QML_IMPORT_PATH:-}" ]; then
        export QML_IMPORT_PATH="$QML2_IMPORT_PATH"
    fi
    if [ -z "${QT_QPA_PLATFORM_PLUGIN_PATH:-}" ]; then
        export QT_QPA_PLATFORM_PLUGIN_PATH="$QT_PLUGIN_PATH/platforms"
    fi
fi

# --- 写启动头（latest.log 覆盖写开头，history 同步）---
{
    echo "=== sujian-launcher startup ==="
    echo "launcherVersion=${LAUNCHER_VERSION}"
    echo "timestamp=${TIMESTAMP}"
    echo "pid=${PID}"
    echo "realBinary=$(basename "$REAL_BINARY")"
    echo "appimage=${IS_APPIMAGE}"
    echo "--- begin real binary output ---"
} > "$LATEST_LOG"
cp "$LATEST_LOG" "$LOG_FILE"

# 导出本次 session 路径给真实 ELF，让 Rust startup recorder 复用同一份 history，
# 不再新建第二份 history，也不覆盖 latest.log（统一 session）。
export SUJIAN_STARTUP_SESSION_LOG="$LOG_FILE"
export SUJIAN_STARTUP_LATEST_LOG="$LATEST_LOG"
export SUJIAN_STARTED_BY_LAUNCHER=1

# history 轮转：保留最近 30 份 startup-*.log。
find "$HISTORY_DIR" -maxdepth 1 -name "startup-*.log" -type f -printf '%T@ %p\n' 2>/dev/null \
    | sort -rn | tail -n +31 | cut -d' ' -f2- | while IFS= read -r f; do
        [ -f "$f" ] && find "$f" -delete 2>/dev/null || true
    done

# --- 退出码记录 ---
EXIT_CODE=0
on_exit() {
    {
        echo "--- end real binary output ---"
        echo "exitCode=${EXIT_CODE}"
        echo "=== launcher exit ==="
    } >> "$LOG_FILE"
    {
        echo "--- end real binary output ---"
        echo "exitCode=${EXIT_CODE}"
        echo "=== launcher exit ==="
    } >> "$LATEST_LOG"
    # 非 0 退出码 = 失败启动，更新 last_failed.log。正常退出不覆盖。
    if [ "$EXIT_CODE" -ne 0 ]; then
        cp "$LOG_FILE" "$STARTUP_DIR/last_failed.log" 2>/dev/null || true
    fi
}
trap on_exit EXIT

# --- 检查真实二进制是否存在且可执行 ---
if [ ! -x "$REAL_BINARY" ]; then
    echo "[sujian-launcher] ERROR: real binary not found or not executable: $REAL_BINARY" >&2
    {
        echo "ERROR: real binary not found or not executable: $REAL_BINARY"
    } >> "$LOG_FILE"
    {
        echo "ERROR: real binary not found or not executable: $REAL_BINARY"
    } >> "$LATEST_LOG"
    EXIT_CODE=127
    exit 127
fi

# Issue #985：ONNX Runtime 随 RPM/AppImage 安装到私有目录，显式加载该库，
# 避免依赖发行版是否另外安装了 onnxruntime。
if [ -z "${SUJIAN_ONNXRUNTIME_LIB:-}" ]; then
    for ort_lib in \
        "${APPDIR:+$APPDIR/usr/lib/sujian/libonnxruntime.so}" \
        "${APPDIR:+$APPDIR/usr/lib64/sujian/libonnxruntime.so}" \
        /usr/lib64/sujian/libonnxruntime.so \
        /usr/lib/sujian/libonnxruntime.so; do
        if [ -n "$ort_lib" ] && [ -f "$ort_lib" ]; then
            SUJIAN_ONNXRUNTIME_LIB="$ort_lib"
            export SUJIAN_ONNXRUNTIME_LIB
            break
        fi
    done
fi

# AppImage 内的模型不在系统路径；把实际目录交给 Rust 平台层解析。
if [ -z "${SUJIAN_CORRECTION_MODEL_DIR:-}" ] && [ -n "${APPDIR:-}" ] \
    && [ -f "$APPDIR/usr/share/sujian/models/macbert4csc/model.onnx" ]; then
    SUJIAN_CORRECTION_MODEL_DIR="$APPDIR/usr/share/sujian/models/macbert4csc"
    export SUJIAN_CORRECTION_MODEL_DIR
fi

# --- 运行真实二进制，stdout/stderr 镜像到两个日志文件和终端 ---
# 临时禁用 errexit 以便捕获 PIPESTATUS[0]（真实二进制的退出码）。
# 2>&1 把 stderr 合并进管道，确保 stderr 也写入日志（不吞掉，只是镜像）。
set +e
"$REAL_BINARY" "$@" 2>&1 | tee -a "$LOG_FILE" | tee -a "$LATEST_LOG"
EXIT_CODE="${PIPESTATUS[0]}"
set -e

exit "$EXIT_CODE"
