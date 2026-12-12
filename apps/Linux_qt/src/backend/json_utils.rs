use cpp::cpp;
use qmetaobject::{QJsonArray, QJsonObject, QJsonValue, QString};

/// 将 Core WriterError 包装为 ResultEnvelope 错误 JSON 字符串。
///
/// Qt QML 层通过 JSON 字符串与 Rust 通信，此函数确保错误响应格式统一。
pub(crate) fn envelope_error_json(error: writer_core::api::WriterError) -> String {
    writer_core::api::ResultEnvelope::<serde_json::Value>::error(error).to_json_string()
}

/// 生成 AppBackend 借用冲突错误 JSON。
///
/// 当 RefCell<AppBackend> 的 borrow/borrow_mut 冲突时调用，
/// 表示 GUI 线程上存在重入调用（不应发生，但需防御性处理）。
pub(crate) fn borrow_conflict_error_json() -> String {
    envelope_error_json(writer_core::api::WriterError::Other(
        "AppBackend 借用冲突，操作未执行".to_string(),
    ))
}

/// serde_json::Value → QJsonValue 递归转换。
///
/// Null → QJsonValue::default()，Number 统一转为 f64（Qt JSON 无整数类型）。
pub(crate) fn serde_value_to_qjson(value: serde_json::Value) -> QJsonValue {
    match value {
        serde_json::Value::Null => QJsonValue::default(),
        serde_json::Value::Bool(v) => QJsonValue::from(v),
        serde_json::Value::Number(v) => QJsonValue::from(v.as_f64().unwrap_or_default()),
        serde_json::Value::String(v) => QJsonValue::from(QString::from(v)),
        serde_json::Value::Array(values) => {
            let mut arr = QJsonArray::default();
            for item in values {
                arr.push(serde_value_to_qjson(item));
            }
            QJsonValue::from(arr)
        }
        serde_json::Value::Object(values) => {
            let mut obj = QJsonObject::default();
            for (key, item) in values {
                obj.insert(&key, serde_value_to_qjson(item));
            }
            QJsonValue::from(obj)
        }
    }
}

pub(crate) fn serde_to_qjson_object(value: serde_json::Value) -> QJsonObject {
    if let serde_json::Value::Object(values) = value {
        let mut obj = QJsonObject::default();
        for (key, item) in values {
            obj.insert(&key, serde_value_to_qjson(item));
        }
        obj
    } else {
        QJsonObject::default()
    }
}

#[allow(dead_code)] // 保留入口: 协议/平台兼容保留。
pub(crate) fn serde_to_qjson_array(value: serde_json::Value) -> QJsonArray {
    if let serde_json::Value::Array(values) = value {
        let mut arr = QJsonArray::default();
        for item in values {
            arr.push(serde_value_to_qjson(item));
        }
        arr
    } else {
        QJsonArray::default()
    }
}

pub(crate) fn bridge_error_object(message_key: &str, code: &str, raw_error: &str) -> QJsonObject {
    let envelope: writer_core::api::ResultEnvelope<serde_json::Value> =
        writer_core::api::ResultEnvelope {
            success: false,
            data: None,
            error_code: Some(code.to_string()),
            message_key: Some(message_key.to_string()),
            message_args: Some(std::collections::HashMap::new()),
            raw_error: Some(raw_error.to_string()),
            diagnostic_operation_id: None,
            failure_stage: None,
            failure_category: None,
            warnings: Vec::new(),
            changed_paths: Vec::new(),
            changed_entities: Vec::new(),
        };
    let value = serde_json::to_value(&envelope)
        .unwrap_or_else(|_| serde_json::json!({"success": false, "errorCode": "JSON_ERROR"}));
    serde_to_qjson_object(value)
}

pub(crate) fn bridge_success_object(data: serde_json::Value) -> QJsonObject {
    let envelope = writer_core::api::ResultEnvelope::success(data);
    let value = serde_json::to_value(envelope.into_value_envelope())
        .unwrap_or_else(|_| serde_json::json!({"success": false, "errorCode": "JSON_ERROR"}));
    serde_to_qjson_object(value)
}

pub(crate) fn qjson_object_from_json(raw: &str) -> QJsonObject {
    match serde_json::from_str::<serde_json::Value>(raw) {
        Ok(value) => serde_to_qjson_object(value),
        Err(e) => bridge_error_object(
            "error.json_parse",
            "JSON_ERROR",
            &format!("无效 Bridge 返回: {}", e),
        ),
    }
}

#[allow(dead_code)] // 保留入口: 协议/平台兼容保留。
pub(crate) fn qjson_array_data_from_json(raw: &str) -> QJsonArray {
    match serde_json::from_str::<serde_json::Value>(raw) {
        Ok(value) => serde_to_qjson_array(
            value
                .get("data")
                .cloned()
                .unwrap_or(serde_json::Value::Array(vec![])),
        ),
        Err(_) => QJsonArray::default(),
    }
}

/// 把 `QJsonObject` 序列化成紧凑 JSON 文本。
///
/// Issue #1072 A2：CXX-Qt 的 QML 边界只能传 `QString`（cxx-qt-lib 没有
/// QJsonObject），返回给 QML 的结构化数据统一走 JSON 文本。
pub(crate) fn qjson_object_to_json(object: &qmetaobject::QJsonObject) -> String {
    // SAFETY: caller 保证 object 指向有效的 QJsonObject；cpp! 只读该对象。
    unsafe {
        cpp!([object as "const QJsonObject *"] -> QString as "QString" {
            return QString::fromUtf8(
                QJsonDocument(*object).toJson(QJsonDocument::Compact));
        })
        .to_string()
    }
}
