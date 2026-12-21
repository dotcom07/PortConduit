import Foundation

enum AppLanguage: String, CaseIterable, Identifiable {
    case system
    case ko
    case en

    static let defaultsKey = "portconduit.language"

    var id: String { rawValue }

    var isKorean: Bool {
        switch self {
        case .ko:
            return true
        case .en:
            return false
        case .system:
            let preferred = Locale.preferredLanguages.first?.lowercased() ?? "en"
            return preferred.hasPrefix("ko")
        }
    }

    var menuLabel: String {
        switch self {
        case .system:
            return isKorean ? "시스템 기본 (한국어)" : "System Default (English)"
        case .ko:
            return "한국어"
        case .en:
            return "English"
        }
    }

    func pick(_ en: String, _ ko: String) -> String {
        isKorean ? ko : en
    }

    static func loadSaved() -> AppLanguage {
        guard let raw = UserDefaults.standard.string(forKey: defaultsKey),
              let parsed = AppLanguage(rawValue: raw)
        else {
            return .system
        }
        return parsed
    }

    func save() {
        UserDefaults.standard.set(rawValue, forKey: Self.defaultsKey)
    }
}
