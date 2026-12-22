#!/bin/sh
# Installe ou met a jour le serveur d'amis d'AC Car Tuner. A lancer avec sudo depuis ce dossier.
set -e
cd "$(dirname "$0")"
sha256sum -c act-server.sha256
id act >/dev/null 2>&1 || useradd --system --home /opt/act-server --shell /usr/sbin/nologin act
install -d -o act -g act -m 750 /opt/act-server /opt/act-server/backups
install -o root -g root -m 755 act-server /usr/local/bin/act-server
install -o root -g root -m 644 act-server.service /etc/systemd/system/act-server.service
systemctl daemon-reload
systemctl enable act-server >/dev/null 2>&1
systemctl restart act-server
sleep 1
systemctl --no-pager --lines=0 status act-server | head -3
echo
curl -fsS http://127.0.0.1:8787/v1/health && echo && echo "OK : serveur d'amis en marche"
