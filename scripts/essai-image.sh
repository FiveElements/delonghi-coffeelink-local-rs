#!/usr/bin/env bash
# Démarre une image sans machine ni réglage, et vérifie qu'elle sert tout ce qu'elle doit.
#
#   scripts/essai-image.sh <image>
set -euo pipefail
image=${1:?image attendue}
nom=essai-image-$$
trap 'docker logs "$nom" 2>&1 | tail -20; docker rm -fv "$nom" >/dev/null' EXIT
docker run -d --name "$nom" -p 127.0.0.1::8000 -e "APP_KEY=base64:$(openssl rand -base64 32)" "$image" >/dev/null
base=http://$(docker port "$nom" 8000/tcp | head -n1)

for _ in $(seq 1 60); do
  curl -fsS -o /dev/null "$base/up" 2>/dev/null && break
  sleep 0.5
done

# Une page, l'API, et les fichiers que le serveur lit sur le disque : oubliés, ils rendraient 404.
script=$(curl -fsS "$base/" | grep -oE '/build/assets/app-[^"]+\.js' | head -n1)
for chemin in /up / /boissons /grains /profils /statistiques /reglages /machines /systeme /mcp-tokens \
  /api/status /api/stats /api/system /api/settings "$script" /boissons/espresso.webp /grains/torrefaction-1.png; do
  octets=$(curl -fsS -o /dev/null -w '%{size_download}' "$base$chemin") || { echo "::error::$chemin ne répond pas"; exit 1; }
  echo "$chemin : $octets octets"
done
curl -fsS "$base/api/status" | grep -q '"port":3000' || { echo "::error::port machine fermé"; exit 1; }
# Sans machine, le conteneur doit quand même se dire sain.
for _ in $(seq 1 90); do
  sante=$(docker inspect -f '{{.State.Health.Status}}' "$nom")
  [ "$sante" = healthy ] && break
  sleep 0.5
done
[ "$sante" = healthy ] || { echo "::error::conteneur $sante : $(curl -s "$base/api/health")"; exit 1; }
# Sans réglage, rien ne doit partir vers une machine.
[ "$(curl -s -o /dev/null -w '%{http_code}' -X POST "$base/api/ecoute")" = 409 ] || { echo "::error::écoute acceptée sans machine"; exit 1; }
[ "$(docker inspect -f '{{.Config.User}}' "$nom")" = 1000:1000 ] || { echo "::error::l'image tourne en root"; exit 1; }
echo "image valide"
