#!/bin/sh
# Install __CLI_BIN__ from a GitHub release of this repo.
# Usage: install.sh [--version vX.Y.Z] [--bin-dir DIR]
set -eu

REPO="pjh456/__SKILL_NAME__"
BIN_NAME="__CLI_BIN__"

usage() {
  cat <<'EOF'
usage: install.sh [--version vX.Y.Z] [--bin-dir DIR]

Install the CLI from the latest GitHub release of this repo, or from a
pinned release tag. The archive checksum is verified before install.

options:
  --version TAG   release tag to install (vX.Y.Z or X.Y.Z); defaults to
                  $PJH_VERSION, then the latest release
  --bin-dir DIR   install directory; defaults to $PJH_BIN_DIR, then
                  $HOME/.local/bin
  -h, --help      show this help and exit

environment:
  PJH_RELEASE_BASE   release download base URL; defaults to the GitHub
                     releases download URL for this repository
EOF
}

version=${PJH_VERSION:-}
bin_dir=${PJH_BIN_DIR:-$HOME/.local/bin}

while [ $# -gt 0 ]; do
  case $1 in
    --version)
      if [ $# -lt 2 ]; then
        echo "install.sh: error: --version needs a value" >&2
        exit 2
      fi
      version=$2
      shift 2
      ;;
    --bin-dir)
      if [ $# -lt 2 ]; then
        echo "install.sh: error: --bin-dir needs a value" >&2
        exit 2
      fi
      bin_dir=$2
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "install.sh: error: unknown argument: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

if [ -n "$version" ]; then
  case $version in
    v*) ;;
    *) version="v$version" ;;
  esac
  case $version in
    v[0-9]*) ;;
    *)
      echo "install.sh: error: invalid version: $version" >&2
      exit 2
      ;;
  esac
fi

for tool in curl tar; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "install.sh: error: $tool is required but not found" >&2
    exit 1
  fi
done

if [ -z "$version" ]; then
  latest_url="https://github.com/$REPO/releases/latest"
  if ! version=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "$latest_url"); then
    echo "install.sh: error: could not resolve latest release at $latest_url" >&2
    exit 1
  fi
  version=${version##*/tag/}
  case $version in
    v[0-9]*) ;;
    *)
      echo "install.sh: error: invalid latest tag: $version" >&2
      exit 2
      ;;
  esac
fi

os=$(uname -s)
arch=$(uname -m)
case $os in
  Linux)
    case $arch in
      x86_64 | amd64) target=x86_64-unknown-linux-gnu ;;
      aarch64 | arm64) target=aarch64-unknown-linux-gnu ;;
      *)
        echo "install.sh: error: unsupported Linux architecture: $arch" >&2
        exit 1
        ;;
    esac
    ;;
  Darwin)
    case $arch in
      x86_64) target=x86_64-apple-darwin ;;
      arm64 | aarch64) target=aarch64-apple-darwin ;;
      *)
        echo "install.sh: error: unsupported macOS architecture: $arch" >&2
        exit 1
        ;;
    esac
    ;;
  MINGW* | MSYS* | CYGWIN*)
    echo "install.sh: error: Windows is not supported here; download the .zip for ${BIN_NAME}-${version}-x86_64-pc-windows-msvc from https://github.com/$REPO/releases and put the .exe on your PATH" >&2
    exit 1
    ;;
  *)
    echo "install.sh: error: unsupported operating system: $os" >&2
    exit 1
    ;;
esac

stage="$BIN_NAME-$version-$target"
archive="$stage.tar.gz"
base=${PJH_RELEASE_BASE:-https://github.com/$REPO/releases/download}/$version

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

curl -fsSL -o "$tmp/$archive" "$base/$archive"
curl -fsSL -o "$tmp/$archive.sha256" "$base/$archive.sha256"

cd "$tmp"
if command -v sha256sum >/dev/null 2>&1; then
  checksum=sha256sum
elif command -v shasum >/dev/null 2>&1; then
  checksum="shasum -a 256"
else
  echo "install.sh: error: need sha256sum or shasum to verify the checksum" >&2
  exit 1
fi
if ! $checksum -c "$archive.sha256" >/dev/null; then
  echo "install.sh: error: checksum mismatch for $archive" >&2
  exit 1
fi

tar -xzf "$archive" -C "$tmp"
if [ ! -f "$tmp/$stage/$BIN_NAME" ]; then
  echo "install.sh: error: $BIN_NAME is missing from $archive" >&2
  exit 1
fi

mkdir -p "$bin_dir"
dest="$bin_dir/$BIN_NAME"
if command -v install >/dev/null 2>&1; then
  install -m 755 "$tmp/$stage/$BIN_NAME" "$dest"
else
  cp "$tmp/$stage/$BIN_NAME" "$dest"
  chmod 755 "$dest"
fi

case ":$PATH:" in
  *":$bin_dir:"*) ;;
  *) echo "install.sh: warning: $bin_dir is not on PATH" >&2 ;;
esac

echo "install.sh: installed $BIN_NAME $version to $dest"