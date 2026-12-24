# Sollstice Mobile (iOS)

This folder holds the native iPhone companion app for Sollstice Desktop.

- `ios/Sollstice/` — SwiftUI app sources, `Info.plist`, icon and accent assets.
- `ios/Sollstice.xcodeproj/` — Xcode 16 project (synchronised folder group) and shared scheme.
- `ios/project.yml` — optional XcodeGen specification.
- `scripts/build_ipa.sh` — macOS build/archive/export script that produces a signed `.ipa` or an unsigned inspection build.
- `../.github/workflows/ios-ipa.yml` — macOS GitHub Actions workflow that builds and uploads the `.ipa`.

Full architecture, API reference, Tailscale setup, signing requirements, test results and the manual configuration checklist are in [docs/MOBILE.md](../../docs/MOBILE.md).

**Status:** the desktop Mobile Access backend and desktop UI are built and tested live on Windows. The iOS project has not been compiled here (no macOS/Xcode on this PC), and no `.ipa` has been produced yet. Build it on a Mac or with the iOS IPA workflow.
