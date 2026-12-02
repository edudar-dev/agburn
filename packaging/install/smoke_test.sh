#!/bin/sh
set -eu

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
REPO_ROOT="$(CDPATH= cd -- "$SCRIPT_DIR/../.." && pwd)"
INSTALL_SH="$SCRIPT_DIR/install.sh"
AGBURN_BIN="${1:-$REPO_ROOT/target/debug/agburn}"
SMOKE_VERSION="0.2.0"

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

[ -x "$AGBURN_BIN" ] || fail "Missing agburn binary at $AGBURN_BIN. Run 'cargo build --offline --locked' first."

case "$(uname -s)" in
  Darwin) host_os="macos" ;;
  Linux) host_os="linux" ;;
  *) fail "Unsupported OS: $(uname -s)" ;;
esac

case "$(uname -m)" in
  arm64 | aarch64) host_arch="arm64" ;;
  x86_64 | amd64) host_arch="x64" ;;
  *) fail "Unsupported arch: $(uname -m)" ;;
esac

host_target="${host_os}-${host_arch}"

compute_sha256() {
  hash_file="$1"
  if command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$hash_file" | awk '{print $1}'
  elif command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$hash_file" | awk '{print $1}'
  else
    fail "shasum or sha256sum is required."
  fi
}

TMPDIR_ROOT="$(mktemp -d)"
cleanup() {
  if [ -n "${TMPDIR_ROOT:-}" ]; then
    rm -rf -- "$TMPDIR_ROOT"
  fi
}
trap cleanup EXIT INT TERM

stage_dir="$TMPDIR_ROOT/stage"
mkdir -p "$stage_dir"
cp "$AGBURN_BIN" "$stage_dir/agburn"
chmod +x "$stage_dir/agburn"

cat >"$stage_dir/ccusage" <<'EOF'
#!/bin/sh
if [ "${1:-}" = "--version" ]; then
  printf '18.0.0\n'
  exit 0
fi
printf '{"sessions":[]}\n'
EOF
chmod +x "$stage_dir/ccusage"

archive_name="agburn-${SMOKE_VERSION}-${host_target}.tar.gz"
archive_path="$TMPDIR_ROOT/$archive_name"
tar -C "$stage_dir" -czf "$archive_path" .

archive_sha="$(compute_sha256 "$archive_path")"
printf '%s  %s\n' "$archive_sha" "$archive_name" >"$TMPDIR_ROOT/SHA256SUMS.txt"

install_dir="$TMPDIR_ROOT/install dir"
install_output="$(
  AGBURN_BASE_URL="file://$TMPDIR_ROOT" \
  AGBURN_INSTALL_DIR="$install_dir" \
  sh "$INSTALL_SH" --version "$SMOKE_VERSION"
)"

[ -x "$install_dir/agburn" ] || fail "agburn was not installed to $install_dir/agburn"
[ -x "$install_dir/ccusage" ] || fail "ccusage was not installed to $install_dir/ccusage"

case "$install_output" in
  *"Installed agburn $SMOKE_VERSION to $install_dir/agburn"*) ;;
  *) fail "Installer output did not include agburn version and path: $install_output" ;;
esac

case "$install_output" in
  *"Installed ccusage 18.0.0 to $install_dir/ccusage"*) ;;
  *) fail "Installer output did not include ccusage version and path: $install_output" ;;
esac

case "$install_output" in
  *"rm -f"*) ;;
  *) fail "Installer output did not include removal instructions: $install_output" ;;
esac

home_dir="$TMPDIR_ROOT/home dir"
mkdir -p "$home_dir"

# Clear PATH of Python, Node, Bun, and npm so execution depends only on installed binaries.
clean_path="$install_dir:/bin"
for tool in python python3 node bun npm; do
  if PATH="$clean_path" command -v "$tool" >/dev/null 2>&1; then
    fail "Expected $tool to be absent from clean_path ($clean_path)"
  fi
done

version_out="$(HOME="$home_dir" PATH="$clean_path" "$install_dir/agburn" --version)"
case "$version_out" in
  *agburn*) ;;
  *) fail "Unexpected --version output: $version_out" ;;
esac

help_out="$(HOME="$home_dir" PATH="$clean_path" "$install_dir/agburn" --help)"
case "$help_out" in
  *agburn*) ;;
  *) fail "Unexpected --help output: $help_out" ;;
esac

json_out="$(HOME="$home_dir" PATH="$clean_path" "$install_dir/agburn" -n 1 -f json)"
[ "$json_out" = "[]" ] || fail "Expected empty JSON array '[]', got: $json_out"

# Verify checksum mismatch is rejected before activation.
bad_sha="0000000000000000000000000000000000000000000000000000000000000000"
if [ "$archive_sha" = "$bad_sha" ]; then
  bad_sha="ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff"
fi
printf '%s  %s\n' "$bad_sha" "$archive_name" >"$TMPDIR_ROOT/SHA256SUMS.txt"

bad_install_dir="$TMPDIR_ROOT/bad install"
if AGBURN_BASE_URL="file://$TMPDIR_ROOT" \
  AGBURN_INSTALL_DIR="$bad_install_dir" \
  sh "$INSTALL_SH" --version "$SMOKE_VERSION" >/dev/null 2>&1
then
  fail "Installer should have failed on SHA-256 mismatch"
fi

[ ! -e "$bad_install_dir/agburn" ] || fail "agburn must not be activated on SHA-256 mismatch"
[ ! -e "$bad_install_dir/ccusage" ] || fail "ccusage must not be activated on SHA-256 mismatch"

echo "install.sh smoke test passed ($host_target)"
