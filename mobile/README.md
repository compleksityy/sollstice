# Sollstice Mobile (iOS)

This folder holds the native iPhone companion app for Sollstice Desktop.

- `ios/Sollstice/` — SwiftUI app sources, `Info.plist`, icon and accent assets.
- `ios/Sollstice.xcodeproj/` — Xcode 16 project (synchronised folder group) and shared scheme.
- `ios/project.yml` — optional XcodeGen specification.
- `scripts/build_ipa.sh` — macOS build/archive/export script that produces a signed `.ipa` or an unsigned inspection build.
- `../.github/workflows/ios-ipa.yml` — macOS GitHub Actions workflow that builds and uploads the `.ipa`.

Full architecture, API reference, Tailscale setup, signing requirements, test results and the manual configuration checklist are in [docs/MOBILE.md](../docs/MOBILE.md).

**Status:** the desktop Mobile Access backend and desktop UI are built and tested live on Windows. The iOS project compiles and archives in GitHub Actions (`iOS IPA` workflow): merged-main run [51667852979](https://github.com/compleksityy/sollstice/actions/runs/51667852979) (commit `3ef5fec`) produced an **unsigned** `Sollstice-1.0.0-unsigned.ipa` (1,009,944 bytes, SHA-256 `ebaf134498c5760aa5cb056dde398ecb36631d2d23602e7d4d005bb9f6c33665`), uploaded as artifact `Sollstice-Mobile-IPA` (artifact ID `17800888621`, zip `1,008,826` bytes). It is **not installable on an iPhone**. No signed `.ipa` exists yet; signing needs an Apple Developer team, certificate and provisioning profile. See [docs/MOBILE.md](../docs/MOBILE.md#5-build-and-install-the-ios-app).
