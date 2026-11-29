// =============================================================================
// cxxqt_json_bridge.h — 解析 JSON 字符串为 cxx-qt-lib 可直接返回的 QJsonObject
// =============================================================================
//
// Issue #1072：迁到 CXX-Qt 的后端要沿用原来的 QML 契约（方法返回 QJsonObject），
// 而 cxx-qt-lib 0.10 只提供 QJsonObject::insert / QJsonArray 只读访问，没给
// “从 JSON 文本构造”的入口。这里补一个最小 C++ 垫片，避免为了迁移去改 QML。
#pragma once

#include <QtCore/QJsonArray>
#include <QtCore/QJsonObject>
#include <string>

/// 把 UTF-8 JSON 文本解析成 QJsonObject；空串或非法 JSON 返回空对象，
/// 与迁移前 `qjson_object_from_json` 的行为一致。
QJsonObject sujian_cxxqt_json_parse_object(const std::string& json);

/// 把 UTF-8 JSON 文本解析成 QJsonArray；空串或非法 JSON 返回空数组。
QJsonArray sujian_cxxqt_json_parse_array(const std::string& json);
