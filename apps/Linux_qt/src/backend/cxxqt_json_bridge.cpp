// =============================================================================
// cxxqt_json_bridge.cpp — QJsonObject 解析垫片（Issue #1072）
// =============================================================================
#include "cxxqt_json_bridge.h"

#include <QtCore/QByteArray>
#include <QtCore/QJsonDocument>

QJsonObject sujian_cxxqt_json_parse_object(const std::string& json) {
    if (json.empty()) {
        return QJsonObject();
    }
    const QJsonDocument document = QJsonDocument::fromJson(
        QByteArray(json.data(), static_cast<qsizetype>(json.size())));
    return document.isObject() ? document.object() : QJsonObject();
}
