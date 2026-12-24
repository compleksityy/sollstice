import SwiftUI
import UIKit

// MARK: - Buttons

struct EmberButtonStyle: ButtonStyle {
    var compact: Bool = false

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: compact ? 15 : 16, weight: .semibold, design: .rounded))
            .foregroundStyle(Color.sOnEmber)
            .padding(.horizontal, compact ? 14 : 18)
            .padding(.vertical, compact ? 9 : 13)
            .background(
                RoundedRectangle(cornerRadius: compact ? 10 : 13, style: .continuous)
                    .fill(Color.sEmber.opacity(configuration.isPressed ? 0.8 : 1))
            )
            .scaleEffect(configuration.isPressed ? 0.98 : 1)
            .animation(.easeOut(duration: 0.12), value: configuration.isPressed)
    }
}

struct SoftButtonStyle: ButtonStyle {
    var compact: Bool = false

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: compact ? 14 : 15, weight: .medium, design: .rounded))
            .foregroundStyle(Color.sForeground)
            .padding(.horizontal, compact ? 12 : 16)
            .padding(.vertical, compact ? 8 : 11)
            .background(
                RoundedRectangle(cornerRadius: compact ? 10 : 12, style: .continuous)
                    .fill(Color.sElevated.opacity(configuration.isPressed ? 0.7 : 1))
            )
            .overlay(
                RoundedRectangle(cornerRadius: compact ? 10 : 12, style: .continuous)
                    .strokeBorder(Color.sBorder, lineWidth: 1)
            )
    }
}

// MARK: - Cards and labels

struct CardView<Content: View>: View {
    var padding: CGFloat = 16
    @ViewBuilder var content: () -> Content

    var body: some View {
        content()
            .padding(padding)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                RoundedRectangle(cornerRadius: BrandMetrics.corner, style: .continuous)
                    .fill(Color.sCard)
            )
            .overlay(
                RoundedRectangle(cornerRadius: BrandMetrics.corner, style: .continuous)
                    .strokeBorder(Color.sBorder, lineWidth: 1)
            )
    }
}

struct SectionLabel: View {
    let text: String

    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text.uppercased())
            .font(.system(size: 11, weight: .semibold, design: .monospaced))
            .tracking(1.2)
            .foregroundStyle(Color.sMuted)
            .frame(maxWidth: .infinity, alignment: .leading)
    }
}

struct StatusPill: View {
    let text: String
    var color: Color = .sSuccess
    var icon: String?

    var body: some View {
        HStack(spacing: 6) {
            if let icon {
                Image(systemName: icon).font(.system(size: 10, weight: .bold))
            } else {
                Circle().fill(color).frame(width: 7, height: 7)
            }
            Text(text)
                .font(.system(size: 12, weight: .semibold, design: .rounded))
                .lineLimit(1)
        }
        .foregroundStyle(color)
        .padding(.horizontal, 10)
        .padding(.vertical, 5)
        .background(Capsule().fill(color.opacity(0.13)))
        .overlay(Capsule().strokeBorder(color.opacity(0.28), lineWidth: 1))
    }
}

struct IconBadge: View {
    let systemName: String
    var tint: Color = .sEmber

    var body: some View {
        Image(systemName: systemName)
            .font(.system(size: 14, weight: .semibold))
            .foregroundStyle(tint)
            .frame(width: 30, height: 30)
            .background(RoundedRectangle(cornerRadius: 9, style: .continuous).fill(tint.opacity(0.13)))
    }
}

// MARK: - Banners

struct MessageBanner: View {
    enum Kind { case error, notice, info }
    let kind: Kind
    let text: String
    var onDismiss: (() -> Void)?

    private var tint: Color {
        switch kind {
        case .error: return .sDanger
        case .notice: return .sEmber
        case .info: return .sMuted
        }
    }

    private var icon: String {
        switch kind {
        case .error: return "exclamationmark.triangle.fill"
        case .notice: return "sparkles"
        case .info: return "info.circle.fill"
        }
    }

    var body: some View {
        HStack(alignment: .top, spacing: 9) {
            Image(systemName: icon)
                .font(.system(size: 12, weight: .semibold))
                .foregroundStyle(tint)
                .padding(.top, 2)
            Text(text)
                .font(.system(size: 13.5, weight: .medium))
                .foregroundStyle(Color.sForeground)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
            if let onDismiss {
                Button(action: onDismiss) {
                    Image(systemName: "xmark")
                        .font(.system(size: 10, weight: .bold))
                        .foregroundStyle(Color.sMuted)
                        .frame(width: 24, height: 24)
                }
                .accessibilityLabel("Dismiss")
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 10)
        .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(tint.opacity(0.11)))
        .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(tint.opacity(0.25), lineWidth: 1))
    }
}

struct EmptyStateView: View {
    let icon: String
    let title: String
    let message: String
    var actionTitle: String?
    var action: (() -> Void)?

    var body: some View {
        VStack(spacing: 12) {
            Image(systemName: icon)
                .font(.system(size: 30, weight: .medium))
                .foregroundStyle(Color.sEmber)
                .padding(14)
                .background(Circle().fill(Color.sEmberSoft))
            Text(title)
                .font(.system(size: 19, weight: .semibold, design: .rounded))
                .foregroundStyle(Color.sForeground)
            Text(message)
                .font(.system(size: 14.5))
                .foregroundStyle(Color.sMuted)
                .multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true)
            if let actionTitle, let action {
                Button(actionTitle, action: action)
                    .buttonStyle(EmberButtonStyle(compact: true))
                    .padding(.top, 4)
            }
        }
        .padding(26)
        .frame(maxWidth: .infinity)
    }
}

// MARK: - Small helpers

extension View {
    func hideKeyboard() {
        UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
    }

    func cardSurface(padding: CGFloat = 16) -> some View {
        self
            .padding(padding)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: BrandMetrics.corner, style: .continuous).fill(Color.sCard))
            .overlay(RoundedRectangle(cornerRadius: BrandMetrics.corner, style: .continuous).strokeBorder(Color.sBorder, lineWidth: 1))
    }
}

struct MetaRow: View {
    let label: String
    let value: String
    var monospaced: Bool = false

    var body: some View {
        HStack(alignment: .firstTextBaseline) {
            Text(label)
                .font(.system(size: 14))
                .foregroundStyle(Color.sMuted)
            Spacer(minLength: 12)
            Text(value)
                .font(monospaced ? .system(size: 13, design: .monospaced) : .system(size: 14, weight: .medium))
                .foregroundStyle(Color.sForeground)
                .multilineTextAlignment(.trailing)
        }
    }
}

struct CopyableCodePill: View {
    let text: String
    @State private var copied = false

    var body: some View {
        Button {
            UIPasteboard.general.string = text
            copied = true
            DispatchQueue.main.asyncAfter(deadline: .now() + 1.4) { copied = false }
        } label: {
            HStack(spacing: 5) {
                Image(systemName: copied ? "checkmark" : "doc.on.doc")
                Text(copied ? "Copied" : "Copy")
            }
            .font(.system(size: 12, weight: .semibold))
            .foregroundStyle(Color.sEmber)
            .padding(.horizontal, 9)
            .padding(.vertical, 5)
            .background(Capsule().fill(Color.sEmber.opacity(0.12)))
        }
        .buttonStyle(.plain)
    }
}
