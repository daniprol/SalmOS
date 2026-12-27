#!/usr/bin/env bash
# Puts the server on Cloudflare: makes the database if there is none, brings its tables up to date, and sends the
# program. What the database has stays. The last line that it prints is the address.
#
#   ./deploy.sh preview    the server to try things on
#   ./deploy.sh real       the one that people use
set -euo pipefail
cd "$(dirname "$0")"

case "${1:-}" in
  preview) environment=preview database=salmos-preview ;;
  real) environment="" database=salmos ;;
  *) echo "Say which one: ./deploy.sh preview, or ./deploy.sh real" >&2; exit 2 ;;
esac

databases=$(npx wrangler d1 list --json)
if ! jq -e --arg name "$database" 'any(.name == $name)' <<<"$databases" >/dev/null; then
  npx wrangler d1 create "$database" </dev/null
fi
npx wrangler d1 migrations apply DB --remote --env "$environment" </dev/null

report=$(mktemp)
trap 'rm -f "$report"' EXIT
WRANGLER_OUTPUT_FILE_PATH="$report" npx wrangler deploy --env "$environment" </dev/null
jq -er 'select(.type == "deploy") | .targets[0]' "$report"
