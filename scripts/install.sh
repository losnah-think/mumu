#!/bin/sh
# Install the latest MUMU CLI on macOS or Linux:
#   curl -fsSL https://github.com/losnah-think/mumu/releases/latest/download/install.sh | sh
# MUMU_INSTALL_DIR changes the folder (default ~/.local/bin).
set -eu

case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) target=aarch64-apple-darwin ;;
  Darwin-x86_64) target=x86_64-apple-darwin ;;
  Linux-x86_64) target=x86_64-unknown-linux-musl ;;
  Linux-aarch64 | Linux-arm64) target=aarch64-unknown-linux-musl ;;
  *)
    echo "mumu: no prebuilt binary for $(uname -s) $(uname -m). Use: cargo install --locked --git https://github.com/losnah-think/mumu --bin mumu" >&2
    exit 1
    ;;
esac

dir="${MUMU_INSTALL_DIR:-$HOME/.local/bin}"
url="https://github.com/losnah-think/mumu/releases/latest/download/mumu-$target.tar.gz"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

curl -fsSL "$url" -o "$tmp/mumu.tar.gz"
curl -fsSL "$url.sha256" -o "$tmp/mumu.sha256"
expected="$(cut -d ' ' -f 1 "$tmp/mumu.sha256")"
if command -v sha256sum >/dev/null; then
  actual="$(sha256sum "$tmp/mumu.tar.gz" | cut -d ' ' -f 1)"
else
  actual="$(shasum -a 256 "$tmp/mumu.tar.gz" | cut -d ' ' -f 1)"
fi
if [ -z "$expected" ] || [ "$expected" != "$actual" ]; then
  echo "mumu: checksum mismatch for mumu-$target.tar.gz, nothing installed" >&2
  exit 1
fi

tar -xzf "$tmp/mumu.tar.gz" -C "$tmp"
mkdir -p "$dir"
mv "$tmp/mumu" "$dir/mumu"
chmod 755 "$dir/mumu"
echo "mumu ($target) installed to $dir/mumu"
case ":$PATH:" in
  *":$dir:"*) ;;
  *) echo "Add it to PATH: export PATH=\"$dir:\$PATH\"" ;;
esac
