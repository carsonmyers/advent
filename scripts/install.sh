#!/bin/sh
# Install adv (CLI + terminal UI) and advent (desktop app) on macOS or Linux.
#
# From the web (latest release):
#   curl -fsSL https://github.com/carsonmyers/advent/releases/latest/download/install.sh | sh
# From an unpacked release folder (this script sits next to adv):
#   sh install.sh
#
# Options (environment variables): ADV_VERSION=v0.2.0 (default: latest), ADV_PREFIX (default:
# ~/.local: the binaries are linked into $ADV_PREFIX/bin), ADV_ARCHIVE=path/to/adv-<target>.tar.gz
# (install a downloaded archive instead of fetching one).
set -eu

repo=${ADV_REPO:-carsonmyers/advent}
prefix=${ADV_PREFIX:-$HOME/.local}

case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) target=aarch64-apple-darwin ;;
    Darwin-x86_64) target=x86_64-apple-darwin ;;
    Linux-x86_64) target=x86_64-unknown-linux-gnu ;;
    *) echo "adv has no prebuilt binaries for $(uname -s) $(uname -m); build from source (see README.md)" >&2; exit 1 ;;
esac

tmp=""
cleanup() { [ -n "$tmp" ] && rm -rf "$tmp"; }
trap cleanup EXIT

here=$(cd "$(dirname "$0")" 2>/dev/null && pwd || echo "")
if [ -n "$here" ] && [ -x "$here/adv" ] && [ -d "$here/share" ]; then
    src=$here
else
    tmp=$(mktemp -d)
    archive=${ADV_ARCHIVE:-}
    if [ -z "$archive" ]; then
        if [ -n "${ADV_VERSION:-}" ]; then rel="download/$ADV_VERSION"; else rel="latest/download"; fi
        url="https://github.com/$repo/releases/$rel/adv-$target.tar.gz"
        echo "Downloading $url"
        archive="$tmp/adv-$target.tar.gz"
        if ! curl -fsSL "$url" -o "$archive"; then
            echo "Download failed. If the repository is private, download adv-$target.tar.gz from the" >&2
            echo "Releases page (or: gh release download --repo $repo -p adv-$target.tar.gz), then run:" >&2
            echo "  ADV_ARCHIVE=path/to/adv-$target.tar.gz sh install.sh" >&2
            exit 1
        fi
    fi
    tar -xzf "$archive" -C "$tmp"
    src="$tmp/adv-$target"
fi

home="$prefix/lib/adv"
rm -rf "$home"
mkdir -p "$home" "$prefix/bin"
cp -R "$src/." "$home/"
# Downloaded with a browser, macOS quarantines the binaries ("cannot be verified"); clear that.
if [ "$(uname -s)" = Darwin ]; then xattr -dr com.apple.quarantine "$home" 2>/dev/null || true; fi
ln -sf "$home/adv" "$prefix/bin/adv"
ln -sf "$home/advent" "$prefix/bin/advent"
echo "Installed adv and advent in $home (linked from $prefix/bin)"

# The language SDKs and templates.
"$home/adv" setup

case ":$PATH:" in
    *":$prefix/bin:"*) ;;
    *)
        echo
        echo "$prefix/bin is not on your PATH. Add this line to your shell profile (~/.zshrc, ~/.bashrc):"
        echo "  export PATH=\"$prefix/bin:\$PATH\""
        ;;
esac
echo
echo "Done. Run \`adv\` for the terminal UI or \`advent\` for the desktop app."
