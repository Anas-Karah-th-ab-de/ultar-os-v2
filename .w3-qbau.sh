set -e
source tools/vm/system-apps.sh; system_apps en
IFS='|' read -r -a l <<<"$SYSTEM_APPS"; P=""
for e in "${l[@]}"; do r=${e#*:}; P="$P -p ${r%%:*}"; done
T="--locked --release --target x86_64-unknown-linux-gnu"
S=""; for s in init busd logd devd compositor launcher settingsd taskd auth desktop pkg volumed call sessiond; do S="$S -p ultar-$s"; done
export RUSTFLAGS="-C target-feature=+crt-static"
cargo build -q $T $S $P --features ultar-store/gui --bins
cargo build -q $T -p ultar-launcher -p ultar-catalog -p phone-e2e --example appstest --example appsprobe --example catalog-sign --example modemdoppel
unset RUSTFLAGS
IMG=1 bash scripts/build-kern.sh
ls -la out/*.img; echo "ziel ${CARGO_TARGET_DIR:-target}"
