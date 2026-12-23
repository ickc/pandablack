# Inside scripts/linux-container: installs Rust (stable), then runs the command.
# rustup-init is fetched by version and checked against its checksum.
set -euo pipefail
rustup=1.29.4
# (musl's ldd exits with a failure, hence not a pipe under pipefail)
if [[ $(ldd --version 2>&1) == *musl* ]]; then libc=musl; else libc=gnu; fi
triple=$(uname -m)-unknown-linux-$libc
case $triple in
    x86_64-unknown-linux-gnu) sum=dd881cd289f588cae10e098b675fe77e2dc66cba7246a2ef2381f33a0f363c13 ;;
    x86_64-unknown-linux-musl) sum=a397e77f0ad7c5238e11a33ac1b3dfe93afe226fe58eea5193b137046c9e1fce ;;
    aarch64-unknown-linux-gnu) sum=62688ed6e38d7331725d3d7d6029811188350be85d74f07f6edf22929a8a9125 ;;
    aarch64-unknown-linux-musl) sum=d1a89ace81f633bc00a712e34a95fb4131609ac7f1f1719657742709b18116c7 ;;
    *) echo "no rustup-init for $triple" >&2; exit 2 ;;
esac
curl -fsSL --proto '=https' --tlsv1.2 -o /tmp/rustup-init \
    "https://static.rust-lang.org/rustup/archive/$rustup/$triple/rustup-init"
echo "$sum  /tmp/rustup-init" | sha256sum -c -
chmod +x /tmp/rustup-init
export RUSTUP_HOME=/tmp/rustup CARGO_HOME=/tmp/cargo CARGO_TARGET_DIR=/tmp/target
/tmp/rustup-init -y -q --no-modify-path --profile minimal --default-toolchain stable
export PATH=$CARGO_HOME/bin:$PATH
exec "$@"
