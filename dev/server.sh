#!/usr/bin/env bash
# Runs a server for development with the people of `people.json`: nobody signs in, everyone says who they are.
# It serves the web app when that was built (`pnpm build` in `ts/`); `pnpm dev` there brings one that follows changes.
set -euo pipefail
cd "$(dirname "$0")/.."

docker compose -f dev/compose.yaml up -d --wait postgres
mkdir -p dev/.run/files

export LISTEN="${LISTEN:-127.0.0.1:8080}"
export PUBLIC_URL="${PUBLIC_URL:-http://$LISTEN}"
export DATABASE_URL="${DATABASE_URL:-postgres://lighttable:lighttable@127.0.0.1:55450/lighttable}"
# "only for development, not secret"
export MASTER_KEY="${MASTER_KEY:-b25seSBmb3IgZGV2ZWxvcG1lbnQsIG5vdCBzZWNyZXQ=}"
export BLOB_STORE="${BLOB_STORE:-file://$PWD/dev/.run/files}"
export SIGN_IN=open
export DIRECTORY_FILE="${DIRECTORY_FILE:-$PWD/dev/people.json}"
if [[ -d ts/app/dist ]]; then
    export WEB_DIR="$PWD/ts/app/dist"
fi

cd rs
exec cargo run -p lighttable-server --bin lighttable
