#!/usr/bin/env bash
# Sets up the owner's signing service and its runner on one Linux machine, as root (docs/archiv/integration/delivery.md,
# "Signing service"):
#
#   sign-dienst-einrichten.sh <freigabe-signers> [<min people>]
#
#   * user ultar-signer (no login): the only one who reads the keys (/opt/ultar/schluessel, sign-schluessel.sh)
#   * the service: /usr/local/lib/ultar-sign/{sign-dienst.py, freigabe.sh, secret-signer.sh} (root's copies, not the
#     job's), systemd ultar-sign.socket (/run/ultar-sign/sock, group ultar-sign) + ultar-sign@.service (no network,
#     read-only system, audit log /var/log/ultar-sign/audit.log)
#   * /etc/ultar-sign/freigabe-signers: who may approve (OpenSSH allowed signers, namespace ultar-freigabe) - root's
#     file on this machine; a change in the repository does not reach it
#   * user ultar-run (group ultar-sign): the runner with the label ultar-signer; with RUNNER_TOKEN=<registration token>
#     and RUNNER_URL=https://github.com/<owner>/<repo> it is registered and installed as a systemd service
# Run again after a change of these files in the repository (it replaces the installed copies).
set -euo pipefail
[ "$(id -u)" = 0 ] || { echo "SIGN-DIENST: als root ausführen" >&2; exit 1; }
SIGNERS=${1:?"sign-dienst-einrichten.sh <freigabe-signers> [<min people>]"}
MIN=${2:-1}
# 0 = test phase: the service signs without the owner's approval (the keys still stay on this machine)
[[ $MIN =~ ^[0-9]$ ]] || { echo "SIGN-DIENST: Mindestzahl 0..9" >&2; exit 1; }
SRC=$(cd "$(dirname "$0")" && pwd -P)
grep -q 'namespaces="ultar-freigabe"' "$SIGNERS" || { echo "SIGN-DIENST: $SIGNERS ist keine Freigabe-Liste" >&2; exit 1; }
for t in python3 openssl ssh-keygen sha256sum cryptsetup; do command -v "$t" >/dev/null || { echo "SIGN-DIENST: $t fehlt" >&2; exit 1; }; done

getent group ultar-sign >/dev/null || groupadd --system ultar-sign
id ultar-signer >/dev/null 2>&1 || useradd --system --home-dir /var/lib/ultar-sign --no-create-home --shell /usr/sbin/nologin ultar-signer
id ultar-run >/dev/null 2>&1 || useradd --create-home --shell /bin/bash ultar-run
usermod -aG ultar-sign ultar-run
chmod 711 /home/ultar-run   # the service reads the release files below the runner's work directory

install -d -m 755 /usr/local/lib/ultar-sign /etc/ultar-sign
install -m 755 "$SRC/sign-dienst.py" "$SRC/freigabe.sh" "$SRC/secret-signer.sh" /usr/local/lib/ultar-sign/
install -m 644 "$SIGNERS" /etc/ultar-sign/freigabe-signers
install -d -m 700 -o ultar-signer -g ultar-signer /var/lib/ultar-sign /var/log/ultar-sign
BASE=${ULTAR_SIGN_BASE:-/opt/ultar}
install -d -m 755 "$BASE" "$BASE/schluessel"
printf 'SIGN_MIN=%s\nSIGN_WINDOW=7200\nSIGN_KEY_DIR=%s/schluessel/keys\n' "$MIN" "$BASE" > /etc/ultar-sign/dienst.env

cat > /etc/systemd/system/ultar-sign.socket <<'EOF'
[Unit]
Description=Ultar signing service (socket)
# Not in sockets.target: a key-opening unit (TPM, LUKS) that orders itself Before= this socket
# runs after basic.target, and sockets.target before basic.target closes a cycle - systemd then
# drops the socket at boot (seen on G2, 17.12.2026: no signing until started by hand).
DefaultDependencies=no
After=sysinit.target ultar-schluessel.service
Before=shutdown.target
Conflicts=shutdown.target

[Socket]
ListenStream=/run/ultar-sign/sock
SocketUser=ultar-signer
SocketGroup=ultar-sign
SocketMode=0660
Accept=yes
MaxConnections=8

[Install]
WantedBy=multi-user.target
EOF
cat > /etc/systemd/system/ultar-sign@.service <<'EOF'
[Unit]
Description=Ultar signing service (one request)

[Service]
User=ultar-signer
Group=ultar-signer
EnvironmentFile=/etc/ultar-sign/dienst.env
ExecStart=/usr/bin/python3 -I /usr/local/lib/ultar-sign/sign-dienst.py
StandardInput=socket
StandardOutput=socket
StandardError=journal
RuntimeMaxSec=900
PrivateNetwork=yes
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=read-only
PrivateTmp=yes
PrivateDevices=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectControlGroups=yes
RestrictAddressFamilies=AF_UNIX
CapabilityBoundingSet=
ReadWritePaths=/var/lib/ultar-sign /var/log/ultar-sign
UMask=0077
EOF
systemctl daemon-reload
systemctl disable ultar-sign.socket 2>/dev/null || true   # old install target sockets.target
systemctl enable --now ultar-sign.socket
echo "SIGN-DIENST: Dienst eingerichtet (Mindestzahl $MIN, Socket /run/ultar-sign/sock)"

if [ -n "${RUNNER_TOKEN:-}" ]; then
  R=/home/ultar-run/actions-runner
  if [ ! -x "$R/config.sh" ]; then
    SRC_RUNNER=${RUNNER_FROM:-/home/ak/actions-runner}
    [ -x "$SRC_RUNNER/config.sh" ] || { echo "SIGN-DIENST: kein Runner zum Kopieren (RUNNER_FROM)" >&2; exit 1; }
    install -d -o ultar-run -g ultar-run "$R"
    tar -C "$SRC_RUNNER" --exclude=./_work --exclude=./_diag --exclude=./.runner --exclude=./.credentials \
      --exclude=./.credentials_rsaparams --exclude=./.env --exclude=./.path --exclude=./run.log -cf - . | tar -C "$R" -xf -
    chown -R ultar-run:ultar-run "$R"
  fi
  su - ultar-run -c "cd $R && ./config.sh --unattended --url '${RUNNER_URL:?}' --token '$RUNNER_TOKEN' \
    --name \"\$(hostname)-signer\" --labels ultar-signer --no-default-labels --work _work --replace"
  printf 'LANG=C.UTF-8\nPATH=/usr/lib/rust-1.97/bin:/usr/local/bin:/usr/bin:/bin\n' > "$R/.env"; chown ultar-run: "$R/.env"
  (cd "$R" && ./svc.sh install ultar-run && ./svc.sh start)
  echo "SIGN-DIENST: Runner ultar-signer läuft als ultar-run (systemd)"
fi
echo "SIGN-DIENST: Schlüssel: sign-schluessel.sh anlegen, dann einlegen <Ordner mit den sieben .pem>"
