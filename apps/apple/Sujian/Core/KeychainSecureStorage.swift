import Foundation
import Security

/// Keychain 实现的 Core `SecureStorageProvider`。
///
/// Core 只通过 UniFFI callback 询问某个 key 的 secret；这里不接触正文。
/// 使用 `kSecClassGenericPassword`，service 固定为应用专属值；iOS/iPadOS 需要
/// 后台同步时也能在锁屏后首次解锁后读取（`kSecAttrAccessibleAfterFirstUnlock`）。
final class KeychainSecureStorage: SecureStorageProvider {
    private let service = "com.xiwei.sujian.secure_storage"

    func getSecret(key: String) throws -> Data? {
        var query = baseQuery(key: key)
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        var item: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &item)
        if status == errSecItemNotFound {
            return nil
        }
        guard status == errSecSuccess else {
            throw mapError(status)
        }
        return item as? Data
    }

    func setSecret(key: String, value: Data) throws {
        let query = baseQuery(key: key)
        let attributes: [String: Any] = [kSecValueData as String: value]
        let updateStatus = SecItemUpdate(query as CFDictionary, attributes as CFDictionary)
        if updateStatus == errSecSuccess {
            return
        }
        if updateStatus == errSecItemNotFound {
            var addQuery = query
            addQuery[kSecValueData as String] = value
            #if os(iOS)
            addQuery[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlock
            #endif
            let addStatus = SecItemAdd(addQuery as CFDictionary, nil)
            guard addStatus == errSecSuccess else {
                throw mapError(addStatus)
            }
            return
        }
        throw mapError(updateStatus)
    }

    func deleteSecret(key: String) throws {
        let status = SecItemDelete(baseQuery(key: key) as CFDictionary)
        if status == errSecSuccess || status == errSecItemNotFound {
            return
        }
        throw mapError(status)
    }

    private func baseQuery(key: String) -> [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: key
        ]
    }

    private func mapError(_ status: OSStatus) -> SecureStorageError {
        switch status {
        case errSecInteractionNotAllowed, errSecNotAvailable:
            return .KeystoreKeyInvalidated
        default:
            return .StorageError
        }
    }
}
