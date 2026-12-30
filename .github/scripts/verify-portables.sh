#!/usr/bin/env bash
# Run from the repository root. Reject an incomplete matrix even if each
# individual platform job passed. Only verified archives enter the checksum file.
set -euo pipefail

version=$(awk -F '"' '/^version = /{print $2;exit}' Cargo.toml)
test -n "$version"
cd dist
lists=$(mktemp -d)
archives=()
for arch in arm64 x64; do
  for platform in Windows macOS Linux; do
    name="teleGaz-$version-$platform-$arch"
    listing="$lists/$name"
    case "$platform" in
      Linux)
        archive="$name.tar.gz"
        tar -tzf "$archive" > "$listing"
        grep -Fxq "$name/teleGaz" "$listing"
        grep -Fxq "$name/runtime-libraries.txt" "$listing"
        ;;
      Windows|macOS)
        archive="$name.zip"
        unzip -tq "$archive"
        unzip -Z1 "$archive" | tr '\\' '/' > "$listing"
        if [[ "$platform" == Windows ]]; then
          grep -Fxq "$name/teleGaz.exe" "$listing"
        else
          grep -Fxq "$name/teleGaz.app/Contents/MacOS/teleGaz" "$listing"
          grep -Fxq "$name/teleGaz.app/Contents/Info.plist" "$listing"
        fi
        ;;
    esac
    for item in README.md LICENSE THIRD_PARTY.md licenses/TinyASR-Apache-2.0.txt; do
      grep -Fxq "$name/$item" "$listing"
    done
    if grep -Ei '(^|/)(models|settings\.json|soda\.json|exports|bench|results|checkpoint|\.git|PRIVACY\.md)(/|$)|\.(wav|mp3|ogg|safetensors|tzf|ckpt|onnx|srt|pdb)$' "$listing"; then
      echo "Unexpected file in $archive" >&2
      exit 1
    fi
    archives+=("$archive")
  done
done
# Names above are exact. A duplicate or an unexpected file must fail the job.
test "$(find . -type f ! -name SHA256SUMS.txt | wc -l)" -eq "${#archives[@]}"
sha256sum "${archives[@]}" > SHA256SUMS.txt
sha256sum -c SHA256SUMS.txt
