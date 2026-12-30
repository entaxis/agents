#!/bin/sh
# Install prebuilt entaxis-agents binaries from GitHub Releases.
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/entaxis/agents/main/scripts/install.sh | sh
#   VERSION=v0.1.0 PREFIX=/usr/local sh scripts/install.sh
#
# Environment:
#   VERSION  Release tag to install (for example v0.1.0). Default: latest release.
#   PREFIX   Install prefix; binaries go to "$PREFIX/bin". Default: $HOME/.local.
#   REPO     GitHub repository that hosts the releases. Default: entaxis/agents.
set -eu

REPO="${REPO:-entaxis/agents}"

err() {
  printf 'install.sh: %s\n' "$*" >&2
  exit 1
}

command -v uname >/dev/null 2>&1 || err "required command not found: uname"
command -v tar >/dev/null 2>&1 || err "required command not found: tar"
command -v awk >/dev/null 2>&1 || err "required command not found: awk"

os_name=$(uname -s)
case "$os_name" in
  Linux) platform_os=linux ;;
  Darwin) platform_os=macos ;;
  *) err "unsupported operating system: $os_name" ;;
esac

arch_name=$(uname -m)
case "$arch_name" in
  x86_64 | amd64) platform_arch=x86_64 ;;
  aarch64 | arm64) platform_arch=aarch64 ;;
  *) err "unsupported architecture: $arch_name" ;;
esac

platform="${platform_os}-${platform_arch}"

version="${VERSION:-}"
if [ -n "$version" ]; then
  base_url="https://github.com/${REPO}/releases/download/${version}"
else
  base_url="https://github.com/${REPO}/releases/latest/download"
fi

download() {
  url="$1"
  out="$2"
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL --retry 3 --retry-delay 2 -o "$out" "$url"
  elif command -v wget >/dev/null 2>&1; then
    wget -q -O "$out" "$url"
  else
    err "need curl or wget to download files"
  fi
}

tmp=$(mktemp -d "${TMPDIR:-/tmp}/entaxis-agents.XXXXXX") || err "cannot create temporary directory"
cleanup() {
  rm -rf "$tmp"
}
trap cleanup EXIT HUP INT TERM

download "${base_url}/SHA256SUMS" "${tmp}/SHA256SUMS" || err "failed to download SHA256SUMS from ${base_url}"

if [ -n "$version" ]; then
  filename="entaxis-agents-${version}-${platform}.tar.gz"
else
  filename=$(awk -v suffix="-${platform}.tar.gz" '
    {
      name = $2
      sub(/^\*/, "", name)
      if (length(name) >= length(suffix) && substr(name, length(name) - length(suffix) + 1) == suffix) {
        print name
        exit
      }
    }
  ' "${tmp}/SHA256SUMS")
  [ -n "$filename" ] || err "no release asset for platform ${platform} found in SHA256SUMS"
fi

expected=$(awk -v target="${filename}" '
  {
    name = $2
    sub(/^\*/, "", name)
    if (name == target) {
      print $1
      exit
    }
  }
' "${tmp}/SHA256SUMS")
[ -n "$expected" ] || err "no checksum for ${filename} found in SHA256SUMS"

download "${base_url}/${filename}" "${tmp}/${filename}" || err "failed to download ${filename} from ${base_url}"

if command -v sha256sum >/dev/null 2>&1; then
  actual=$(sha256sum "${tmp}/${filename}" | awk '{ print $1 }')
elif command -v shasum >/dev/null 2>&1; then
  actual=$(shasum -a 256 "${tmp}/${filename}" | awk '{ print $1 }')
elif command -v openssl >/dev/null 2>&1; then
  actual=$(openssl dgst -sha256 "${tmp}/${filename}" | awk '{ print $NF }')
else
  err "need sha256sum, shasum or openssl to verify the checksum"
fi

expected=$(printf '%s' "$expected" | tr 'A-F' 'a-f')
actual=$(printf '%s' "$actual" | tr 'A-F' 'a-f')
if [ "$expected" != "$actual" ]; then
  err "checksum mismatch for ${filename}: expected ${expected}, got ${actual}"
fi

mkdir -p "${tmp}/extract"
tar -xzf "${tmp}/${filename}" -C "${tmp}/extract" || err "failed to extract ${filename}"

srcdir=$(find "${tmp}/extract" -mindepth 1 -maxdepth 1 -type d | head -n 1)
if [ -z "$srcdir" ]; then
  srcdir="${tmp}/extract"
fi

bindir="${PREFIX:-${HOME}/.local}/bin"
mkdir -p "$bindir"

for name in entaxis-chat entaxis-window agents-gateway agents-tool agents-worker; do
  src="${srcdir}/bin/${name}"
  [ -f "$src" ] || err "missing bin/${name} in ${filename}"
  dest="${bindir}/${name}"
  cp "$src" "${dest}.installing.$$"
  chmod 755 "${dest}.installing.$$"
  mv -f "${dest}.installing.$$" "$dest"
done

ln -sf "entaxis-window" "${bindir}/entaxis"
ln -sf "entaxis-chat" "${bindir}/entaxis-tui"

printf 'installed %s (%s) into %s (commands: entaxis, entaxis-tui)\n' "$filename" "$platform" "$bindir"
