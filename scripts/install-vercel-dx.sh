#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
version=0.7.10
toolchain=$(sed -n 's/^channel = "\([^"]*\)"/\1/p' "$root/rust-toolchain.toml")
: "${VERCEL_DX_ROOT:=$root/.tools/vercel-dx}"
rustup_home=${RUSTUP_HOME:-$HOME/.rustup}
mkdir -p "$rustup_home"
exec 9>>"$rustup_home/monolith-vercel-dx.lock"
python3 -c 'import fcntl; fcntl.flock(9, fcntl.LOCK_EX)'
export PATH="$VERCEL_DX_ROOT/bin:$PATH"
if ! command -v rustup >/dev/null 2>&1; then
  temporary=$(mktemp -d)
  trap 'rm -rf "$temporary"' EXIT
  curl --fail --location --retry 3 https://sh.rustup.rs --output "$temporary/rustup-init.sh"
  bash "$temporary/rustup-init.sh" -y --profile minimal --default-toolchain "$toolchain"
  export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
fi
cd "$root"
unset RUSTUP_TOOLCHAIN
rustup toolchain install
if command -v dx >/dev/null 2>&1 && [[ $(dx --version) == "dioxus $version "* ]]; then
  echo "Using cached Dioxus CLI $version"
else
  # Compile on the build host so its libc, rather than a release-binary libc, defines compatibility.
  cargo +"$toolchain" install dioxus-cli --version "$version" --locked --root "$VERCEL_DX_ROOT"
fi
dx --version
