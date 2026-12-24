#!/usr/bin/env bash
# Build Sollstice Mobile for iPhone and package a distributable .ipa.
#
# Requirements (macOS only):
#   - macOS 14+ with Xcode 16+ (xcodebuild, iOS SDK)
#   - Optional: xcodegen (brew install xcodegen) to regenerate the project
#   - For a signed, installable .ipa: an Apple Developer team ID
#       DEVELOPMENT_TEAM=ABCDE12345 ./build_ipa.sh --method development
#     Xcode automatic signing creates/updates the provisioning profile.
#     For CI, export an App Store Connect API key (.p8) and set
#       ASC_API_KEY_PATH, ASC_KEY_ID, ASC_ISSUER_ID.
#   - Without a team ID the script builds an UNSIGNED .ipa for inspection
#     only. It is NOT installable on an iPhone until signed.
#
# Usage:
#   ./build_ipa.sh [--team TEAM_ID] [--method development|ad-hoc|app-store-connect|release-testing]
#                  [--unsigned] [--regenerate] [--clean]
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
MOBILE_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
IOS_DIR="$MOBILE_DIR/ios"
BUILD_DIR="$MOBILE_DIR/build"
PROJECT="$IOS_DIR/Sollstice.xcodeproj"
SCHEME="Sollstice"
CONFIGURATION="Release"
BUNDLE_ID="com.sollstice.mobile"
MARKETING_VERSION="1.0.0"

TEAM="${DEVELOPMENT_TEAM:-${APPLE_TEAM_ID:-}}"
ASC_KEY_ID="${ASC_KEY_ID:-${ASC_API_KEY_ID:-}}"
ASC_ISSUER_ID="${ASC_ISSUER_ID:-${ASC_API_KEY_ISSUER_ID:-}}"
METHOD="${EXPORT_METHOD:-development}"
UNSIGNED=0
REGENERATE=0
CLEAN=0

usage() {
  sed -n '2,24p' "$0" | sed 's/^# \{0,1\}//'
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --team) TEAM="${2:-}"; shift 2 ;;
    --team=*) TEAM="${1#*=}"; shift ;;
    --method) METHOD="${2:-}"; shift 2 ;;
    --method=*) METHOD="${1#*=}"; shift ;;
    --unsigned) UNSIGNED=1; shift ;;
    --regenerate) REGENERATE=1; shift ;;
    --clean) CLEAN=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown option: $1" >&2; usage >&2; exit 2 ;;
  esac
done

case "$METHOD" in
  development|ad-hoc|app-store-connect|release-testing) ;;
  *) echo "Unsupported export method: $METHOD" >&2; exit 2 ;;
esac

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "error: building an iOS .ipa needs macOS with Xcode. This host is $(uname -s)." >&2
  echo "       Run this script on a Mac, or use the GitHub Actions workflow .github/workflows/ios-ipa.yml." >&2
  exit 1
fi

if ! command -v xcodebuild >/dev/null 2>&1; then
  echo "error: xcodebuild was not found. Install Xcode 16 or newer and run: sudo xcode-select -s /Applications/Xcode.app" >&2
  exit 1
fi

mkdir -p "$BUILD_DIR"

if [[ "$CLEAN" == "1" ]]; then
  rm -rf "$BUILD_DIR/Sollstice.xcarchive" "$BUILD_DIR/export" "$BUILD_DIR/ipa-unsigned" "$BUILD_DIR/DerivedData"
fi

if [[ "$REGENERATE" == "1" ]]; then
  if ! command -v xcodegen >/dev/null 2>&1; then
    echo "error: --regenerate needs XcodeGen (brew install xcodegen)." >&2
    exit 1
  fi
  echo "==> Regenerating Sollstice.xcodeproj from project.yml"
  (cd "$IOS_DIR" && xcodegen generate --spec project.yml)
fi

if [[ ! -d "$PROJECT" ]]; then
  echo "error: $PROJECT is missing. Run with --regenerate after installing XcodeGen." >&2
  exit 1
fi

AUTH_ARGS=()
if [[ -n "${ASC_API_KEY_PATH:-}" && -n "${ASC_KEY_ID:-}" && -n "${ASC_ISSUER_ID:-}" ]]; then
  AUTH_ARGS=(
    -authenticationKeyPath "$ASC_API_KEY_PATH"
    -authenticationKeyID "$ASC_KEY_ID"
    -authenticationKeyIssuerID "$ASC_ISSUER_ID"
  )
fi

ARCHIVE_PATH="$BUILD_DIR/Sollstice.xcarchive"
DERIVED_PATH="$BUILD_DIR/DerivedData"
rm -rf "$ARCHIVE_PATH" "$BUILD_DIR/export" "$BUILD_DIR/ipa-unsigned"

COMMON_ARGS=(
  -project "$PROJECT"
  -scheme "$SCHEME"
  -configuration "$CONFIGURATION"
  -destination "generic/platform=iOS"
  -archivePath "$ARCHIVE_PATH"
  -derivedDataPath "$DERIVED_PATH"
  CODE_SIGN_STYLE=Automatic
  MARKETING_VERSION="$MARKETING_VERSION"
)

echo "==> Archiving Sollstice ($CONFIGURATION, bundle $BUNDLE_ID)"

if [[ "$UNSIGNED" == "1" || -z "$TEAM" ]]; then
  if [[ "$UNSIGNED" != "1" ]]; then
    echo "!! No Apple Developer team ID was provided."
    echo "!! Building an UNSIGNED .ipa. It is for inspection only and CANNOT be installed on an iPhone."
    echo "!! Set DEVELOPMENT_TEAM (or pass --team) and install a signing certificate to get an installable .ipa."
  else
    echo "==> Unsigned build requested (output will NOT be installable)."
  fi
  xcodebuild "${COMMON_ARGS[@]}" \
    DEVELOPMENT_TEAM="" \
    CODE_SIGNING_ALLOWED=NO \
    CODE_SIGNING_REQUIRED=NO \
    CODE_SIGN_IDENTITY="" \
    archive

  APP_PATH="$ARCHIVE_PATH/Products/Applications/Sollstice.app"
  if [[ ! -d "$APP_PATH" ]]; then
    echo "error: archive did not produce Sollstice.app at $APP_PATH" >&2
    exit 1
  fi
  mkdir -p "$BUILD_DIR/ipa-unsigned/Payload"
  cp -R "$APP_PATH" "$BUILD_DIR/ipa-unsigned/Payload/"
  OUTPUT="$BUILD_DIR/Sollstice-${MARKETING_VERSION}-unsigned.ipa"
  rm -f "$OUTPUT"
  (cd "$BUILD_DIR/ipa-unsigned" && zip -qry "$OUTPUT" Payload)
  echo "==> Created UNSIGNED archive: $OUTPUT (not installable until signed)"
else
  echo "==> Signing team: $TEAM · export method: $METHOD"
  xcodebuild "${COMMON_ARGS[@]}" \
    -allowProvisioningUpdates \
    "${AUTH_ARGS[@]}" \
    DEVELOPMENT_TEAM="$TEAM" \
    archive

  EXPORT_PLIST="$BUILD_DIR/ExportOptions.plist"
  cat > "$EXPORT_PLIST" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>method</key>
	<string>${METHOD}</string>
	<key>teamID</key>
	<string>${TEAM}</string>
	<key>signingStyle</key>
	<string>automatic</string>
	<key>stripSwiftSymbols</key>
	<true/>
	<key>compileBitcode</key>
	<false/>
	<key>destination</key>
	<string>export</string>
	<key>uploadSymbols</key>
	<true/>
</dict>
</plist>
EOF

  echo "==> Exporting signed .ipa"
  xcodebuild -exportArchive \
    -archivePath "$ARCHIVE_PATH" \
    -exportOptionsPlist "$EXPORT_PLIST" \
    -exportPath "$BUILD_DIR/export" \
    -allowProvisioningUpdates \
    "${AUTH_ARGS[@]}"

  IPA_FILE="$(find "$BUILD_DIR/export" -maxdepth 1 -name '*.ipa' | head -n 1)"
  if [[ -z "$IPA_FILE" ]]; then
    echo "error: exportArchive did not produce an .ipa" >&2
    exit 1
  fi
  OUTPUT="$BUILD_DIR/Sollstice-${MARKETING_VERSION}.ipa"
  cp "$IPA_FILE" "$OUTPUT"

  # Confirm the exported app really carries a signature.
  TMP_CHECK="$BUILD_DIR/ipa-check"
  rm -rf "$TMP_CHECK" && mkdir -p "$TMP_CHECK"
  unzip -q "$OUTPUT" -d "$TMP_CHECK"
  if codesign -dv "$TMP_CHECK/Payload/Sollstice.app" >/dev/null 2>&1; then
    echo "==> Signature verified by codesign."
  else
    echo "error: the exported .ipa has no valid code signature." >&2
    exit 1
  fi
  rm -rf "$TMP_CHECK"
fi

echo "==> SHA-256"
shasum -a 256 "$OUTPUT" | tee "${OUTPUT}.sha256"
ls -lh "$OUTPUT"
echo "Done: $OUTPUT"
