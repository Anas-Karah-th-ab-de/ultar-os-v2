#!/usr/bin/env bash
# Prepares a fresh Ubuntu 24.04 container so an agent can build and test everything that does not need
# real hardware: Rust 1.97 (rust-toolchain.toml) with rust-src and the UEFI target for the kernel,
# QEMU + OVMF for the kernel end-to-end tests, and the tools those scripts call.
# Idempotent; takes a few minutes the first time. Usage: tools/agent/setup.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
need=(qemu-system-x86 ovmf mtools dosfstools e2fsprogs gcc make busybox-static python3 acpica-tools openssh-client cryptsetup-bin sudo gdisk parted xxd socat netcat-openbsd curl zstd cpio qemu-utils file)
missing=()
for p in "${need[@]}"; do dpkg -s "$p" >/dev/null 2>&1 || missing+=("$p"); done
if [ "${#missing[@]}" -gt 0 ]; then
  echo "setup: installing ${missing[*]}"
  SUDO=""; [ "$(id -u)" -ne 0 ] && SUDO="sudo"
  $SUDO apt-get update -qq
  DEBIAN_FRONTEND=noninteractive $SUDO apt-get install -y -qq "${missing[@]}"
fi
rustup toolchain install 1.97.0 --profile minimal -c rustfmt -c clippy -c rust-src -t x86_64-unknown-uefi >/dev/null 2>&1 || true
rustup component add rust-src --toolchain 1.97.0 >/dev/null 2>&1 || true
rustup target add x86_64-unknown-uefi --toolchain 1.97.0 >/dev/null 2>&1 || true
git config user.name  >/dev/null 2>&1 || git config user.name  "Ultar Agent"
git config user.email >/dev/null 2>&1 || git config user.email "agent@invalid"
if [ -r /dev/kvm ] && [ -w /dev/kvm ]; then echo "setup: KVM available (tests run fast)"; else echo "setup: no /dev/kvm - QEMU tests run in emulation (slow, still valid)"; fi
echo "setup: ok"
