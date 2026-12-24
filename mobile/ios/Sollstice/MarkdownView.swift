import Foundation
import SwiftUI
import UIKit

// MARK: - Markdown parser

struct MarkdownBlock: Identifiable {
    enum Kind {
        case paragraph(String)
        case heading(Int, String)
        case code(language: String, text: String)
        case bullets([String])
        case numbered([String])
        case quote(String)
        case divider
    }

    let id = UUID()
    let kind: Kind
}

enum MarkdownParser {
    static func parse(_ source: String) -> [MarkdownBlock] {
        let normalized = source.replacingOccurrences(of: "\r\n", with: "\n")
        let lines = normalized.components(separatedBy: "\n")
        var blocks: [MarkdownBlock] = []
        var paragraph: [String] = []
        var index = 0

        func flushParagraph() {
            guard !paragraph.isEmpty else { return }
            blocks.append(MarkdownBlock(kind: .paragraph(paragraph.joined(separator: "\n"))))
            paragraph = []
        }

        while index < lines.count {
            let raw = lines[index]
            let trimmed = raw.trimmingCharacters(in: .whitespaces)

            if trimmed.hasPrefix("```") {
                flushParagraph()
                let language = String(trimmed.dropFirst(3)).trimmingCharacters(in: .whitespaces)
                var codeLines: [String] = []
                index += 1
                while index < lines.count, !lines[index].trimmingCharacters(in: .whitespaces).hasPrefix("```") {
                    codeLines.append(lines[index])
                    index += 1
                }
                if index < lines.count { index += 1 }
                blocks.append(MarkdownBlock(kind: .code(language: language, text: codeLines.joined(separator: "\n"))))
                continue
            }

            if trimmed.isEmpty {
                flushParagraph()
                index += 1
                continue
            }

            if let heading = headingLevel(trimmed) {
                flushParagraph()
                let text = String(trimmed.dropFirst(heading + 1)).trimmingCharacters(in: .whitespaces)
                blocks.append(MarkdownBlock(kind: .heading(heading, text)))
                index += 1
                continue
            }

            if trimmed == "---" || trimmed == "***" || trimmed == "___" {
                flushParagraph()
                blocks.append(MarkdownBlock(kind: .divider))
                index += 1
                continue
            }

            if trimmed.hasPrefix(">") {
                flushParagraph()
                var quoteLines: [String] = []
                while index < lines.count {
                    let t = lines[index].trimmingCharacters(in: .whitespaces)
                    guard t.hasPrefix(">") else { break }
                    quoteLines.append(String(t.dropFirst()).trimmingCharacters(in: .whitespaces))
                    index += 1
                }
                blocks.append(MarkdownBlock(kind: .quote(quoteLines.joined(separator: "\n"))))
                continue
            }

            if bulletText(trimmed) != nil {
                flushParagraph()
                var items: [String] = []
                while index < lines.count {
                    let t = lines[index].trimmingCharacters(in: .whitespaces)
                    guard let item = bulletText(t) else { break }
                    items.append(item)
                    index += 1
                }
                blocks.append(MarkdownBlock(kind: .bullets(items)))
                continue
            }

            if orderedText(trimmed) != nil {
                flushParagraph()
                var items: [String] = []
                while index < lines.count {
                    let t = lines[index].trimmingCharacters(in: .whitespaces)
                    guard let item = orderedText(t) else { break }
                    items.append(item)
                    index += 1
                }
                blocks.append(MarkdownBlock(kind: .numbered(items)))
                continue
            }

            paragraph.append(raw.trimmingCharacters(in: .whitespaces))
            index += 1
        }
        flushParagraph()
        return blocks
    }

    private static func headingLevel(_ line: String) -> Int? {
        var count = 0
        for ch in line {
            if ch == "#" { count += 1 } else { break }
            if count > 6 { return nil }
        }
        guard (1...6).contains(count) else { return nil }
        let rest = line.dropFirst(count)
        guard rest.hasPrefix(" ") else { return nil }
        return count
    }

    private static func bulletText(_ line: String) -> String? {
        for prefix in ["- ", "* ", "+ ", "• "] where line.hasPrefix(prefix) {
            return String(line.dropFirst(prefix.count)).trimmingCharacters(in: .whitespaces)
        }
        return nil
    }

    private static func orderedText(_ line: String) -> String? {
        guard let match = line.range(of: "^\\d+[.)]\\s+", options: .regularExpression) else { return nil }
        return String(line[match.upperBound...]).trimmingCharacters(in: .whitespaces)
    }
}

// MARK: - Syntax highlighting

enum CodeHighlighter {
    private static let keywordList: Set<String> = [
        "func", "let", "var", "const", "class", "struct", "enum", "protocol", "extension", "import", "from",
        "return", "if", "else", "elif", "for", "while", "in", "of", "as", "is", "async", "await", "try",
        "catch", "throw", "throws", "defer", "guard", "switch", "case", "default", "break", "continue",
        "def", "self", "Self", "nil", "null", "None", "true", "false", "True", "False", "public", "private",
        "internal", "fileprivate", "open", "static", "final", "override", "fn", "pub", "use", "match",
        "impl", "trait", "where", "new", "type", "interface", "extends", "implements", "export", "function",
        "void", "int", "float", "double", "string", "bool", "boolean", "char", "mut", "ref", "package",
        "with", "lambda", "yield", "pass", "raise", "except", "finally", "global", "nonlocal", "del"
    ]

    private static let tokenColor = Color(hex: 0xE6E1DA)
    private static let keywordColor = Color(hex: 0xC5A6F0)
    private static let typeColor = Color(hex: 0x8AB7E8)
    private static let stringColor = Color(hex: 0x9BD18B)
    private static let numberColor = Color(hex: 0xE8925A)
    private static let commentColor = Color(hex: 0x7D8590)

    private struct Token {
        let range: Range<String.Index>
        let color: Color
        let priority: Int
    }

    /// Lightweight offline syntax highlighting for fenced code blocks.
    /// Builds the attributed string from non-overlapping chunks so it does not
    /// depend on attributed-string index mapping.
    static func highlight(_ code: String, language: String) -> AttributedString {
        let font = Font.system(size: 13, weight: .regular, design: .monospaced)
        guard !code.isEmpty else { return AttributedString() }
        var tokens: [Token] = []
        let full = NSRange(code.startIndex..., in: code)

        func collect(_ pattern: String, options: NSRegularExpression.Options, color: Color, priority: Int) {
            guard let regex = try? NSRegularExpression(pattern: pattern, options: options) else { return }
            for match in regex.matches(in: code, options: [], range: full) {
                guard let range = Range(match.range, in: code), !range.isEmpty else { continue }
                tokens.append(Token(range: range, color: color, priority: priority))
            }
        }

        collect("\\b[A-Za-z_][A-Za-z0-9_]*\\b", options: [], color: typeColor, priority: 1)
        collect("\\b(?:true|false|nil|null|None|True|False)\\b", options: [], color: keywordColor, priority: 3)
        collect("(?m)(//[^\\n]*|/\\*[\\s\\S]*?\\*/|#[^\\n]*|--[^\\n]*)", options: [], color: commentColor, priority: 5)
        collect("\"(?:\\\\.|[^\"\\\\])*\"|'(?:\\\\.|[^'\\\\])*'|`[^`]*`", options: [], color: stringColor, priority: 4)
        collect("\\b\\d+(?:\\.\\d+)?\\b", options: [], color: numberColor, priority: 2)

        // Keywords are matched as words and checked against the keyword set.
        if let regex = try? NSRegularExpression(pattern: "\\b[A-Za-z_][A-Za-z0-9_]*\\b", options: []) {
            for match in regex.matches(in: code, options: [], range: full) {
                guard let range = Range(match.range, in: code) else { continue }
                let word = String(code[range])
                if keywordList.contains(word) {
                    tokens.append(Token(range: range, color: keywordColor, priority: 3))
                }
            }
        }

        // Resolve overlaps: earlier start wins; on ties the higher priority wins.
        let sorted = tokens.sorted { a, b in
            if a.range.lowerBound != b.range.lowerBound { return a.range.lowerBound < b.range.lowerBound }
            if a.priority != b.priority { return a.priority > b.priority }
            return a.range.upperBound > b.range.upperBound
        }
        var chosen: [Token] = []
        var cursor = code.startIndex
        for token in sorted where token.range.lowerBound >= cursor {
            chosen.append(token)
            cursor = token.range.upperBound
        }

        var result = AttributedString()
        var position = code.startIndex
        func appendChunk(_ range: Range<String.Index>, color: Color) {
            guard !range.isEmpty else { return }
            var chunk = AttributedString(String(code[range]))
            chunk.foregroundColor = color
            chunk.font = font
            result.append(chunk)
        }
        for token in chosen {
            appendChunk(position..<token.range.lowerBound, color: tokenColor)
            appendChunk(token.range, color: token.color)
            position = token.range.upperBound
        }
        appendChunk(position..<code.endIndex, color: tokenColor)
        return result
    }
}

// MARK: - Code block view

struct CodeBlockView: View {
    let language: String
    let code: String
    @State private var copied = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text(language.isEmpty ? "code" : language.lowercased())
                    .font(.system(size: 11, weight: .semibold, design: .monospaced))
                    .foregroundStyle(Color(hex: 0x9CA3AF))
                Spacer()
                Button {
                    UIPasteboard.general.string = code
                    copied = true
                    DispatchQueue.main.asyncAfter(deadline: .now() + 1.4) { copied = false }
                } label: {
                    HStack(spacing: 5) {
                        Image(systemName: copied ? "checkmark" : "doc.on.doc")
                        Text(copied ? "Copied" : "Copy")
                    }
                    .font(.system(size: 11.5, weight: .semibold))
                    .foregroundStyle(copied ? Color(hex: 0x9BD18B) : Color(hex: 0xE8925A))
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Copy code")
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
            .background(Color(hex: 0x15181C))

            ScrollView(.horizontal, showsIndicators: false) {
                Text(CodeHighlighter.highlight(code, language: language))
                    .textSelection(.enabled)
                    .padding(12)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            .background(Color(hex: 0x0C0E11))
        }
        .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(Color.white.opacity(0.08), lineWidth: 1))
    }
}

// MARK: - Markdown view

struct MarkdownView: View {
    let text: String
    var compact: Bool = false

    var body: some View {
        let blocks = MarkdownParser.parse(text)
        VStack(alignment: .leading, spacing: compact ? 7 : 10) {
            ForEach(blocks) { block in
                blockView(block)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    @ViewBuilder
    private func blockView(_ block: MarkdownBlock) -> some View {
        switch block.kind {
        case .paragraph(let content):
            inline(content)
                .font(.system(size: compact ? 15 : 16))
                .foregroundStyle(Color.sForeground)
                .lineSpacing(2)
                .fixedSize(horizontal: false, vertical: true)

        case .heading(let level, let content):
            inline(content)
                .font(.system(size: headingSize(level), weight: .semibold, design: .rounded))
                .foregroundStyle(Color.sForeground)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.top, level <= 2 ? 3 : 1)

        case .code(let language, let code):
            CodeBlockView(language: language, code: code)

        case .bullets(let items):
            VStack(alignment: .leading, spacing: 5) {
                ForEach(items.indices, id: \.self) { i in
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text("•")
                            .font(.system(size: 15, weight: .bold))
                            .foregroundStyle(Color.sEmber)
                        inline(items[i])
                            .font(.system(size: compact ? 15 : 16))
                            .foregroundStyle(Color.sForeground)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
            }

        case .numbered(let items):
            VStack(alignment: .leading, spacing: 5) {
                ForEach(items.indices, id: \.self) { i in
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text("\(i + 1).")
                            .font(.system(size: 14, weight: .semibold, design: .monospaced))
                            .foregroundStyle(Color.sEmber)
                        inline(items[i])
                            .font(.system(size: compact ? 15 : 16))
                            .foregroundStyle(Color.sForeground)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
            }

        case .quote(let content):
            HStack(alignment: .top, spacing: 10) {
                RoundedRectangle(cornerRadius: 2)
                    .fill(Color.sEmber)
                    .frame(width: 3)
                inline(content)
                    .font(.system(size: compact ? 14.5 : 15.5))
                    .foregroundStyle(Color.sMuted)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(.vertical, 2)

        case .divider:
            Rectangle()
                .fill(Color.sBorder)
                .frame(height: 1)
                .padding(.vertical, 2)
        }
    }

    private func headingSize(_ level: Int) -> CGFloat {
        switch level {
        case 1: return compact ? 21 : 23
        case 2: return compact ? 19 : 20
        case 3: return compact ? 17 : 18
        default: return compact ? 15.5 : 16.5
        }
    }

    private func inline(_ raw: String) -> Text {
        let options = AttributedString.MarkdownParsingOptions(interpretedSyntax: .inlineOnlyPreservingWhitespace)
        if let attributed = try? AttributedString(markdown: raw, options: options) {
            return Text(attributed)
        }
        return Text(raw)
    }
}

// MARK: - Copyable plain text

struct CopyTextButton: View {
    let text: String
    @State private var copied = false

    var body: some View {
        Button {
            UIPasteboard.general.string = text
            copied = true
            DispatchQueue.main.asyncAfter(deadline: .now() + 1.4) { copied = false }
        } label: {
            Image(systemName: copied ? "checkmark" : "doc.on.doc")
                .font(.system(size: 12, weight: .semibold))
                .foregroundStyle(copied ? Color.sSuccess : Color.sMuted)
                .frame(width: 28, height: 28)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(copied ? "Copied" : "Copy message")
    }
}
