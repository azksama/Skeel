#!/usr/bin/env bash
# Build on an Apple Silicon Mac with both Rust targets installed.
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=12.0
profile=$(mktemp -d)
export SKEEL_HOME="$profile"
bundle=src-tauri/target/universal-apple-darwin/release/bundle/macos/Skeel.app
image=dist-macos/Skeel-mac-Universal.dmg
version=$(node -p "require('./package.json').version")
if [[ "${1:-}" != "--package-only" ]]; then
  npx --no-install tauri build --target universal-apple-darwin --bundles app
fi
plist="$bundle/Contents/Info.plist"
test "$(plutil -extract CFBundleShortVersionString raw "$plist")" = "$version"
test "$(plutil -extract CFBundleURLTypes.0.CFBundleURLSchemes.0 raw "$plist")" = skeel
binary="$bundle/Contents/MacOS/$(plutil -extract CFBundleExecutable raw "$plist")"
lipo "$binary" -verify_arch arm64 x86_64
lipo -info "$binary"
# This package uses an ad-hoc signature, without a Developer ID or notarization.
codesign --force --sign - --timestamp=none "$bundle"
codesign --verify --deep --strict --verbose=2 "$bundle"

# Exercise the packaged app, not an unbundled Cargo binary.
mkdir -p "$profile/skills/example"
printf '%s\n' '---' 'name: example' 'description: Run Playwright regression tests with coverage' '---' >"$profile/skills/example/SKILL.md"
printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"search","arguments":{"query":"example","tag":"tests"}}}' |
  "$binary" --mcp-stdio | node -e "const r=JSON.parse(require('fs').readFileSync(0,'utf8')); require('assert').equal(JSON.parse(r.result.content[0].text)[0].slug,'example')"
port=$(node -e 'const s=require("net").createServer().listen(0,"127.0.0.1",()=>{console.log(s.address().port);s.close()})')
printf '{"port":%s,"preferredTransport":"stdio","customScanDirs":[],"onboardingCompleted":true,"checkAppUpdates":false,"checkSkillUpdates":false}\n' "$port" >"$profile/settings.json"
"$binary" &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
for i in {1..30}; do
  kill -0 "$pid"
  if curl -sf "http://127.0.0.1:$port/health" -o "$profile/health.json"; then break; fi
  sleep 1
done
node -e 'const h=require(process.argv[1]),a=require("assert");a.equal(h.ok,true);a.equal(h.skillsCount,1);a.equal(h.version,process.argv[2])' "$profile/health.json" "$version"
kill "$pid"
wait "$pid" || true
trap - EXIT

mkdir -p dist-macos "$profile/volume"
ditto "$bundle" "$profile/volume/Skeel.app"
ln -s /Applications "$profile/volume/Applications"
hdiutil create -ov -format UDZO -fs HFS+ -volname "Skeel $version" -srcfolder "$profile/volume" "$image"
hdiutil verify "$image"
shasum -a 256 "$image"
