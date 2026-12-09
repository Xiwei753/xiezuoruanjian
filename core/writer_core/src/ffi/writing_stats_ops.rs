use std::{ffi::CString, os::raw::c_char};

use super::{c_str_to_rust, err_json, ok_json, with_app_service};

/// # Safety
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_get_writing_stats() -> *mut c_char {
    match with_app_service(|svc| {
        let now = chrono::Utc::now();
        let end = now.format("%Y-%m-%d").to_string();
        let start = (now - chrono::Duration::days(30))
            .format("%Y-%m-%d")
            .to_string();
        let summary = svc
            .get_writing_stats_summary(start, end)
            .map_err(|e| format!("{}", e))?;
        Ok(summary)
    }) {
        Ok(data) => ok_json(data),
        Err(e) => err_json("UNKNOWN_ERROR", &e),
    }
}

/// 读取两个 C 字符串日期参数，任一为空/非 UTF-8 就返回 None（由调用方转错误 JSON）。
///
/// # Safety
/// `start_date` / `end_date` 都必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串。
unsafe fn read_date_pair(
    start_date: *const c_char,
    end_date: *const c_char,
) -> Option<(String, String)> {
    let start = c_str_to_rust(start_date).ok()?;
    let end = c_str_to_rust(end_date).ok()?;
    if start.is_empty() || end.is_empty() {
        return None;
    }
    Some((start.to_string(), end.to_string()))
}

/// 当前作品的今日写作汇总；日期按 Core 本地日历确定。
///
/// # Safety
/// project_id 必须指向合法 NUL 结尾 UTF-8 字符串。返回值由 writer_core_free_string 释放。
#[no_mangle]
pub unsafe extern "C" fn writer_core_get_today_project_writing_stats_summary(
    project_id: *const c_char,
) -> *mut c_char {
    let project_id = match c_str_to_rust(project_id) {
        Ok(value) if !value.is_empty() => value,
        _ => return err_json("INVALID_ARGUMENT", "project_id is required"),
    };
    match with_app_service(|svc| {
        svc.get_today_project_writing_stats_summary(&project_id)
            .map_err(|error| error.to_string())
    }) {
        Ok(data) => ok_json(data),
        Err(error) => err_json("UNKNOWN_ERROR", &error),
    }
}

/// 按调用方给定的日期区间取写作统计汇总。
///
/// # Safety
/// `start_date` / `end_date` 必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串。
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_get_writing_stats_summary(
    start_date: *const c_char,
    end_date: *const c_char,
) -> *mut c_char {
    // SAFETY: 上面的 # Safety 前置条件由 C 调用方保证（合法 NUL 结尾 UTF-8 字符串）。
    let (start, end) = match unsafe { read_date_pair(start_date, end_date) } {
        Some(pair) => pair,
        None => {
            return err_json(
                "INVALID_ARGUMENT",
                "start_date and end_date must be non-empty UTF-8 strings",
            )
        }
    };
    match with_app_service(|svc| {
        svc.get_writing_stats_summary(start, end)
            .map_err(|e| format!("{}", e))
    }) {
        Ok(data) => ok_json(data),
        Err(e) => err_json("UNKNOWN_ERROR", &e),
    }
}

/// 按调用方给定的日期区间和分桶粒度取写作速度曲线。
///
/// # Safety
/// `start_date` / `end_date` 必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串。
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_get_writing_speed_curve(
    start_date: *const c_char,
    end_date: *const c_char,
    bucket_minutes: u32,
) -> *mut c_char {
    // SAFETY: 上面的 # Safety 前置条件由 C 调用方保证（合法 NUL 结尾 UTF-8 字符串）。
    let (start, end) = match unsafe { read_date_pair(start_date, end_date) } {
        Some(pair) => pair,
        None => {
            return err_json(
                "INVALID_ARGUMENT",
                "start_date and end_date must be non-empty UTF-8 strings",
            )
        }
    };
    match with_app_service(|svc| {
        svc.get_writing_speed_curve(start, end, bucket_minutes)
            .map_err(|e| format!("{}", e))
    }) {
        Ok(data) => ok_json(data),
        Err(e) => err_json("UNKNOWN_ERROR", &e),
    }
}

/// 读取本次启动后的平均时速，同时保存已观测到的会话区间。
///
/// # Safety
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_sample_writing_session_pace(
    launched_at_ms: i64,
) -> *mut c_char {
    match with_app_service(|svc| {
        svc.sample_writing_session_pace(launched_at_ms)
            .map_err(|e| e.to_string())
    }) {
        Ok(data) => ok_json(data),
        Err(e) => err_json("UNKNOWN_ERROR", &e),
    }
}

/// 按编辑事务上报写作统计。
///
/// 平台端在编辑事务发生时调本函数，把编辑事实（cause + contentDelta）原样送进来，
/// `cause → EventSource` 和各计数字段的映射由 Core 决定，端侧不猜 source。
///
/// 只用于没有逐字 `changes` 的老格式事件；带 `changes` 的编辑事务由平台把冻结
/// 事实交给 [`writer_core_build_editor_proof_batch_json`] 生成显式批次，统计与
/// 证明随正文一次提交，不再空跑一笔必被 Core 丢弃的统计调用（Issue #1069）。
///
/// # Safety
/// `event_json` 必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串，内容为
/// [`crate::api::EditorChangeStatsInputDto`] 的 JSON。返回 false 表示解析或落盘失败。
#[no_mangle]
pub unsafe extern "C" fn writer_core_record_editor_change_stats(event_json: *const c_char) -> bool {
    let json_str = match c_str_to_rust(event_json) {
        Ok(s) => s,
        Err(_) => return false,
    };
    with_app_service(|svc| {
        let input: crate::api::EditorChangeStatsInputDto =
            serde_json::from_str(&json_str).map_err(|e| format!("invalid stats input: {}", e))?;
        svc.record_editor_change_stats(input)
            .map_err(|e| format!("{}", e))
    })
    .is_ok()
}

/// 把一批编辑事实投影成 Core 定义的证明批次（Issue #1069）。
///
/// 入参是 `[EditorChangeStatsInputDto]` 的 JSON；返回的 ResultEnvelope
/// `data` 是 `[ChapterProofProjection]` 的 JSON 字符串，可直接作为正文保存
/// 请求的 `proofBatchJson`。设备身份、source 分类与投影都在 Core 完成，
/// 平台不手拼证明。
///
/// # Safety
/// `events_json` 必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串。
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_build_editor_proof_batch_json(
    events_json: *const c_char,
) -> *mut c_char {
    let events_json = match c_str_to_rust(events_json) {
        Ok(value) => value,
        Err(error) => return err_json("INVALID_ARGUMENT", &error.to_string()),
    };
    match with_app_service(|svc| {
        svc.build_editor_proof_batch_json(events_json)
            .map_err(|error| error.to_string())
    }) {
        Ok(json) => ok_json(json),
        Err(error) => err_json("UNKNOWN_ERROR", &error),
    }
}

/// Only wrap complete JSON serialized by Core (including its fixed empty-state
/// object). Never use this for a string received directly from the caller.
/// This avoids parsing the full chapter/map into a second tree on every frame.
fn proof_json_envelope(result: Result<String, String>) -> *mut c_char {
    match result {
        Ok(json) => CString::new(format!(r#"{{"success":true,"data":{json}}}"#)).map_or_else(
            |error| err_json("SERDE_ERROR", &error.to_string()),
            CString::into_raw,
        ),
        Err(error) => err_json("UNKNOWN_ERROR", &error),
    }
}

/// 按章节回放证明事件。请求/响应都是 JSON，播放器只渲染 Core 返回的状态。
///
/// # Safety
/// `request_json` 必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串，内容为
/// `ProofReplayRequest` 的 camelCase JSON。
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_replay_chapter_proof_json(
    request_json: *const c_char,
) -> *mut c_char {
    let request_json = match c_str_to_rust(request_json) {
        Ok(value) => value,
        Err(error) => return err_json("INVALID_ARGUMENT", &error.to_string()),
    };
    proof_json_envelope(with_app_service(|svc| {
        svc.replay_chapter_proof_json(request_json)
            .map_err(|error| error.to_string())
    }))
}

/// 导出章节证明包。包内包含历史正文，调用方 UI 必须先明确提示用户。
///
/// # Safety
/// `chapter_id` / `device_id` 必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串。
/// `device_id` 为空时由 Core 选择本机分区。
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_export_chapter_proof_json(
    chapter_id: *const c_char,
    device_id: *const c_char,
) -> *mut c_char {
    let chapter_id = match c_str_to_rust(chapter_id) {
        Ok(value) => value,
        Err(error) => return err_json("INVALID_ARGUMENT", &error.to_string()),
    };
    let device_id = match c_str_to_rust(device_id) {
        Ok(value) => value,
        Err(error) => return err_json("INVALID_ARGUMENT", &error.to_string()),
    };
    proof_json_envelope(with_app_service(|svc| {
        svc.export_chapter_proof_json(chapter_id, device_id)
            .map_err(|error| error.to_string())
    }))
}

/// 列出某设备/章节的完整正文检查点。
///
/// # Safety
/// `device_id` / `chapter_id` 必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串。
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_list_proof_checkpoints_json(
    device_id: *const c_char,
    chapter_id: *const c_char,
) -> *mut c_char {
    let device_id = match c_str_to_rust(device_id) {
        Ok(value) => value,
        Err(error) => return err_json("INVALID_ARGUMENT", &error.to_string()),
    };
    let chapter_id = match c_str_to_rust(chapter_id) {
        Ok(value) => value,
        Err(error) => return err_json("INVALID_ARGUMENT", &error.to_string()),
    };
    match with_app_service(|svc| {
        svc.list_proof_checkpoints_json(device_id, chapter_id)
            .map_err(|error| error.to_string())
    }) {
        Ok(json) => match serde_json::from_str::<serde_json::Value>(&json) {
            Ok(value) => ok_json(value),
            Err(error) => err_json("SERDE_ERROR", &error.to_string()),
        },
        Err(error) => err_json("UNKNOWN_ERROR", &error),
    }
}

/// 星图统计（当前保留文字、操作来源、真实星图时长）。
///
/// # Safety
/// `start_date` / `end_date` 必须是以 NUL 结尾的 UTF-8 C 字符串；
/// `project_id` 可为 NULL。返回调用方持有的 C 字符串。
#[no_mangle]
pub unsafe extern "C" fn writer_core_get_starmap_stats_json(
    start_date: *const c_char,
    end_date: *const c_char,
    project_id: *const c_char,
) -> *mut c_char {
    // SAFETY: the caller provides valid NUL-terminated date strings.
    let Some((start_date, end_date)) = (unsafe { read_date_pair(start_date, end_date) }) else {
        return err_json("INVALID_ARGUMENT", "invalid date range");
    };
    let project_id = match optional_c_str(project_id) {
        Ok(value) => value,
        Err(error) => return err_json("INVALID_ARGUMENT", &format!("invalid project id: {error}")),
    };
    match with_app_service(|svc| {
        svc.get_starmap_stats_json(start_date, end_date, project_id)
            .map_err(|error| error.to_string())
    }) {
        Ok(json) => match serde_json::from_str::<serde_json::Value>(&json) {
            Ok(value) => ok_json(value),
            Err(error) => err_json("SERDE_ERROR", &error.to_string()),
        },
        Err(error) => err_json("UNKNOWN_ERROR", &error),
    }
}

/// 回放星图手写证明。`request_json` 为 `StarMapReplayRequest` 的 camelCase JSON。
///
/// # Safety
/// `request_json` 必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串。
#[no_mangle]
pub unsafe extern "C" fn writer_core_replay_starmap_proof_json(
    request_json: *const c_char,
) -> *mut c_char {
    let request_json = match c_str_to_rust(request_json) {
        Ok(value) => value,
        Err(error) => return err_json("INVALID_ARGUMENT", &error.to_string()),
    };
    proof_json_envelope(with_app_service(|svc| {
        svc.replay_starmap_proof_json(request_json)
            .map_err(|error| error.to_string())
    }))
}

/// 导出星图证明包。包含历史图结构，UI 必须先提示用户。
///
/// # Safety
/// `starmap_id` / `device_id` 必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串。
#[no_mangle]
pub unsafe extern "C" fn writer_core_export_starmap_proof_json(
    starmap_id: *const c_char,
    device_id: *const c_char,
) -> *mut c_char {
    let starmap_id = match c_str_to_rust(starmap_id) {
        Ok(value) => value,
        Err(error) => return err_json("INVALID_ARGUMENT", &error.to_string()),
    };
    let device_id = match c_str_to_rust(device_id) {
        Ok(value) => value,
        Err(error) => return err_json("INVALID_ARGUMENT", &error.to_string()),
    };
    proof_json_envelope(with_app_service(|svc| {
        svc.export_starmap_proof_json(starmap_id, device_id)
            .map_err(|error| error.to_string())
    }))
}

/// 列出某设备/星图分支的回放检查点。
///
/// # Safety
/// `device_id` / `starmap_id` 必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串。
#[no_mangle]
pub unsafe extern "C" fn writer_core_list_starmap_proof_checkpoints_json(
    device_id: *const c_char,
    starmap_id: *const c_char,
) -> *mut c_char {
    let device_id = match c_str_to_rust(device_id) {
        Ok(value) => value,
        Err(error) => return err_json("INVALID_ARGUMENT", &error.to_string()),
    };
    let starmap_id = match c_str_to_rust(starmap_id) {
        Ok(value) => value,
        Err(error) => return err_json("INVALID_ARGUMENT", &error.to_string()),
    };
    match with_app_service(|svc| {
        svc.list_starmap_proof_checkpoints_json(device_id, starmap_id)
            .map_err(|error| error.to_string())
    }) {
        Ok(json) => match serde_json::from_str::<serde_json::Value>(&json) {
            Ok(value) => ok_json(value),
            Err(error) => err_json("SERDE_ERROR", &error.to_string()),
        },
        Err(error) => err_json("UNKNOWN_ERROR", &error),
    }
}

/// 上报一段平台已测量的前台写作计时切片。
///
/// # Safety
/// `segment_json` 必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串，内容为
/// [`crate::api::WritingActivitySegmentInputDto`] 的 JSON。返回 false 表示解析或落盘失败。
#[no_mangle]
pub unsafe extern "C" fn writer_core_record_writing_activity_segment(
    segment_json: *const c_char,
) -> bool {
    let json_str = match c_str_to_rust(segment_json) {
        Ok(s) => s,
        Err(_) => return false,
    };
    with_app_service(|svc| {
        let input: crate::api::WritingActivitySegmentInputDto = serde_json::from_str(&json_str)
            .map_err(|e| format!("invalid writing activity segment input: {}", e))?;
        svc.record_writing_activity_segment(input)
            .map_err(|e| format!("{}", e))
    })
    .is_ok()
}

/// 单作品写作档案（#934）：开写日期、累计人工码字、单日最高纪录、写作天数。
///
/// # Safety
/// `project_id` 必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串。
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_get_project_writing_lifetime_stats(
    project_id: *const c_char,
) -> *mut c_char {
    let project_id = match c_str_to_rust(project_id) {
        Ok(id) if !id.is_empty() => id,
        _ => {
            return err_json(
                "INVALID_ARGUMENT",
                "project_id must be a non-empty UTF-8 string",
            )
        }
    };
    match with_app_service(|svc| {
        svc.get_project_writing_lifetime_stats(project_id)
            .map_err(|e| format!("{}", e))
    }) {
        Ok(data) => ok_json(data),
        Err(e) => err_json("UNKNOWN_ERROR", &e),
    }
}

/// 读取可选的 C 字符串参数：NULL 或空串都表示「未提供」。
///
/// 无效 UTF-8 返回 `Err`，由调用方转成 `INVALID_ARGUMENT` 错误信封。
fn optional_c_str(value: *const c_char) -> Result<Option<String>, i32> {
    if value.is_null() {
        return Ok(None);
    }
    let text = c_str_to_rust(value)?;
    Ok(if text.is_empty() { None } else { Some(text) })
}

/// 统计页 Explorer 一次性快照（#944）：生涯摘要 + 四张时段卡 + 选中时段详情。
///
/// `preset` 固定为 `"last7Days"` / `"last30Days"` / `"last6Months"` /
/// `"lifetime"` / `"custom"`；`custom_start` / `custom_end` 是可选的自选闭区间
/// （两端包含），NULL 或空串表示未提供，`custom` 必须提供两端。
/// 参数非法（未知 preset / 只给一端 / 日期格式错 / 起止颠倒）返回
/// `INVALID_ARGUMENT`，其余失败返回 `UNKNOWN_ERROR`。
///
/// # Safety
/// 三个参数都必须是 NULL 或指向合法的、以 NUL 结尾的 UTF-8 C 字符串。
/// Returns a caller-owned C string. Free with `writer_core_free_string`.
#[no_mangle]
pub unsafe extern "C" fn writer_core_get_writing_stats_explorer(
    preset: *const c_char,
    custom_start: *const c_char,
    custom_end: *const c_char,
) -> *mut c_char {
    let preset = match c_str_to_rust(preset) {
        Ok(value) => value,
        Err(_) => return err_json("INVALID_ARGUMENT", "preset must be a UTF-8 string"),
    };
    let custom_start = match optional_c_str(custom_start) {
        Ok(value) => value,
        Err(_) => return err_json("INVALID_ARGUMENT", "custom_start must be a UTF-8 string"),
    };
    let custom_end = match optional_c_str(custom_end) {
        Ok(value) => value,
        Err(_) => return err_json("INVALID_ARGUMENT", "custom_end must be a UTF-8 string"),
    };
    // 参数校验与 Core 查询共用同一份规则（calendar::parse_explorer_query），
    // 非法输入在进入服务前就返回 INVALID_ARGUMENT。
    if let Err(e) = crate::writing_stats::calendar::parse_explorer_query(
        &preset,
        custom_start.as_deref(),
        custom_end.as_deref(),
    ) {
        return err_json("INVALID_ARGUMENT", &e.to_string());
    }
    match with_app_service(|svc| {
        svc.get_elapsed_writing_stats_explorer(
            &preset,
            custom_start.as_deref(),
            custom_end.as_deref(),
        )
        .map_err(|e| format!("{}", e))
    }) {
        Ok(data) => ok_json(data),
        Err(e) => err_json("UNKNOWN_ERROR", &e),
    }
}

/// 每日码字日历（#956）：指定公历年的逐日人工输入真值快照。
///
/// `year` 必须在 Core 允许的公历年份范围内（与 `get_heatmap_snapshot`
/// 共用同一份校验规则），越界返回 `INVALID_ARGUMENT`；其余失败返回
/// `UNKNOWN_ERROR`。
///
/// # Safety
/// 该函数没有需要解引用的指针参数；返回的 C 字符串由调用方所有，
/// 用 `writer_core_free_string` 释放。
#[no_mangle]
pub extern "C" fn writer_core_get_writing_stats_heatmap(year: i32) -> *mut c_char {
    if let Err(e) = crate::writing_stats::api::validate_heatmap_year(year) {
        return err_json("INVALID_ARGUMENT", &e.to_string());
    }
    match with_app_service(|svc| {
        svc.get_writing_stats_heatmap(year)
            .map_err(|e| format!("{}", e))
    }) {
        Ok(data) => ok_json(data),
        Err(e) => err_json("UNKNOWN_ERROR", &e),
    }
}

#[cfg(test)]
#[path = "writing_stats_ops_tests.rs"]
mod tests;

/// Registers the local platform's human-readable name. It is sync metadata, not proof data.
/// # Safety
/// `name` must point to a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn writer_core_register_proof_device_system_name(
    name: *const c_char,
) -> bool {
    // SAFETY: the caller supplies a valid C string.
    let Ok(name) = (unsafe { c_str_to_rust(name) }) else {
        return false;
    };
    with_app_service(|svc| {
        svc.register_proof_device_system_name(&name)
            .map_err(|e| e.to_string())
    })
    .is_ok()
}

#[cfg(test)]
mod proof_json_envelope_tests {
    use super::*;

    #[test]
    fn serialized_proof_stays_an_object_and_preserves_text() {
        let data = serde_json::json!({ "text": "正文\n\"反斜杠\\\0", "position": 2 });
        let pointer = proof_json_envelope(Ok(data.to_string()));
        // SAFETY: the helper returns one owned, non-null CString allocation.
        let returned = unsafe { CString::from_raw(pointer) };
        let parsed: serde_json::Value = serde_json::from_slice(returned.as_bytes()).unwrap();
        assert_eq!(parsed["success"], true);
        assert_eq!(parsed["data"], data);
    }
}
