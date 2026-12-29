#!/usr/bin/env bash
# Ce que la CI vérifie avant l'image : elle appelle ce même script, les deux ne peuvent pas diverger.
#
#   scripts/verifier.sh                       tout, serveur et interface côte à côte
#   scripts/verifier.sh serveur|interface     une seule moitié
set -euo pipefail
moi=$(cd "$(dirname "$0")" && pwd)/$(basename "$0")
cd "$(dirname "$moi")/.."

etape() {
  local debut=$SECONDS
  echo "== $*"
  "$@"
  echo "== $* : $((SECONDS - debut)) s"
}

serveur() {
  etape cargo fmt --all --check
  etape cargo clippy --workspace --all-targets --locked -- -D warnings
  etape cargo test --workspace --locked
}

interface() {
  cd app
  [ -d node_modules ] || etape npm ci --no-audit --no-fund
  etape npm run check
  etape npm run types:check
  etape npm run test
  etape npm run build
}

case "${1:-tout}" in
  serveur | interface) "$1" ;;
  tout)
    journal=$(mktemp)
    trap 'rm -f "$journal"' EXIT
    bash "$moi" interface >"$journal" 2>&1 &
    codes=0
    bash "$moi" serveur || codes=1
    wait $! || codes=1
    cat "$journal"
    [ "$codes" = 0 ] && echo "tout est bon, $SECONDS s" || { echo "des vérifications ont échoué" >&2; exit 1; }
    ;;
  *) echo "usage : $0 [serveur|interface]" >&2; exit 2 ;;
esac
