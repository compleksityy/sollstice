import SwiftUI
import UIKit

// MARK: - Brand palette (matches src/index.css on the desktop)

extension UIColor {
    convenience init(hex: UInt32, alpha: CGFloat = 1) {
        self.init(
            red: CGFloat((hex >> 16) & 0xFF) / 255.0,
            green: CGFloat((hex >> 8) & 0xFF) / 255.0,
            blue: CGFloat(hex & 0xFF) / 255.0,
            alpha: alpha
        )
    }
}

extension Color {
    init(hex: UInt32, alpha: Double = 1) {
        self.init(uiColor: UIColor(hex: hex, alpha: CGFloat(alpha)))
    }

    private static func dynamic(dark: UInt32, light: UInt32) -> Color {
        Color(uiColor: UIColor { traits in
            traits.userInterfaceStyle == .dark ? UIColor(hex: dark) : UIColor(hex: light)
        })
    }

    /// Page background: #0b0c0e dark, #f4f2ed light.
    static let sBackground = dynamic(dark: 0x0B0C0E, light: 0xF4F2ED)
    /// Raised cards: #111316 dark, #fbfaf7 light.
    static let sCard = dynamic(dark: 0x111316, light: 0xFBFBF8)
    /// Slightly raised controls inside cards.
    static let sElevated = dynamic(dark: 0x181B20, light: 0xFFFFFF)
    static let sForeground = dynamic(dark: 0xF2EFE9, light: 0x14161A)
    static let sMuted = dynamic(dark: 0xA7A8AC, light: 0x5F646C)
    static let sBorder = dynamic(dark: 0x262A30, light: 0xE1DDD4)
    /// Ember accent: #e8925a dark, #c25f2b light.
    static let sEmber = dynamic(dark: 0xE8925A, light: 0xC25F2B)
    static let sEmberSoft = dynamic(dark: 0x2A1D14, light: 0xF3E2D5)
    static let sOnEmber = Color(hex: 0x1C1209)
    static let sSuccess = dynamic(dark: 0x62C391, light: 0x2E8B5F)
    static let sDanger = dynamic(dark: 0xF07A6A, light: 0xC0392B)
    static let sWarning = dynamic(dark: 0xE5B15C, light: 0xA66A12)
}

enum BrandMetrics {
    static let corner: CGFloat = 16
    static let smallCorner: CGFloat = 11
    static let pagePadding: CGFloat = 16
}

// MARK: - Brand mark

struct BrandMark: View {
    var size: CGFloat = 44

    var body: some View {
        RoundedRectangle(cornerRadius: size * 0.26, style: .continuous)
            .fill(Color(hex: 0x0B0C0E))
            .overlay(
                RoundedRectangle(cornerRadius: size * 0.26, style: .continuous)
                    .strokeBorder(Color.sEmber.opacity(0.35), lineWidth: 1)
            )
            .overlay(
                Text("S")
                    .font(.system(size: size * 0.56, weight: .bold, design: .rounded))
                    .foregroundStyle(
                        LinearGradient(
                            colors: [Color(hex: 0xF6C49C), Color(hex: 0xE8925A), Color(hex: 0xC25F2B)],
                            startPoint: .top,
                            endPoint: .bottom
                        )
                    )
            )
            .frame(width: size, height: size)
            .accessibilityHidden(true)
    }
}

// MARK: - Haptics

enum Haptics {
    static func tap(_ enabled: Bool) {
        guard enabled else { return }
        UIImpactFeedbackGenerator(style: .light).impactOccurred()
    }

    static func press(_ enabled: Bool) {
        guard enabled else { return }
        UIImpactFeedbackGenerator(style: .medium).impactOccurred()
    }

    static func selection(_ enabled: Bool) {
        guard enabled else { return }
        UISelectionFeedbackGenerator().selectionChanged()
    }

    static func success(_ enabled: Bool) {
        guard enabled else { return }
        UINotificationFeedbackGenerator().notificationOccurred(.success)
    }

    static func warning(_ enabled: Bool) {
        guard enabled else { return }
        UINotificationFeedbackGenerator().notificationOccurred(.warning)
    }

    static func error(_ enabled: Bool) {
        guard enabled else { return }
        UINotificationFeedbackGenerator().notificationOccurred(.error)
    }
}

// MARK: - Formatting helpers

enum SollsticeFormat {
    private static let isoFractional: ISO8601DateFormatter = {
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return f
    }()

    private static let isoPlain: ISO8601DateFormatter = {
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime]
        return f
    }()

    private static let sqlUTC: DateFormatter = {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(identifier: "UTC")
        f.dateFormat = "yyyy-MM-dd HH:mm:ss"
        return f
    }()

    static func date(from raw: String) -> Date? {
        if let d = isoFractional.date(from: raw) { return d }
        if let d = isoPlain.date(from: raw) { return d }
        return sqlUTC.date(from: raw)
    }

    static func relative(_ raw: String) -> String {
        guard let d = date(from: raw) else { return "" }
        let delta = Date().timeIntervalSince(d)
        if delta < 45 { return "just now" }
        let formatter = RelativeDateTimeFormatter()
        formatter.unitsStyle = .abbreviated
        return formatter.localizedString(for: d, relativeTo: Date())
    }

    static func time(_ raw: String) -> String {
        guard let d = date(from: raw) else { return "" }
        let f = DateFormatter()
        f.timeStyle = .short
        f.dateStyle = .none
        return f.string(from: d)
    }

    static func dayAndTime(_ raw: String) -> String {
        guard let d = date(from: raw) else { return "" }
        let f = DateFormatter()
        f.dateStyle = .medium
        f.timeStyle = .short
        return f.string(from: d)
    }

    static func bytes(_ value: Int64?) -> String {
        guard let value, value > 0 else { return "" }
        let formatter = ByteCountFormatter()
        formatter.countStyle = .file
        return formatter.string(fromByteCount: value)
    }

    static func compactNumber(_ value: Int) -> String {
        if value >= 1_000_000_000 { return String(format: "%.1fB", Double(value) / 1_000_000_000) }
        if value >= 1_000_000 { return String(format: "%.1fM", Double(value) / 1_000_000) }
        if value >= 1_000 { return String(format: "%.0fK", Double(value) / 1_000) }
        return "\(value)"
    }
}
