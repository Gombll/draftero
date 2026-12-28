#!/usr/bin/env bash
# Comprueba que el conector acepta un certificado autofirmado en 127.0.0.1.
set -e
cd "$(dirname "$0")/.." && source scripts/env.sh
dir=$(mktemp -d)
MSYS_NO_PATHCONV=1 openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj "/CN=rclient" -keyout "$(cygpath -m "$dir")/k.pem" -out "$(cygpath -m "$dir")/c.pem" 2>/dev/null
printf 'HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{"ok":true}' > "$dir/ok.json"
(cd "$dir" && exec openssl s_server -accept 45443 -key k.pem -cert c.pem -HTTP -quiet) </dev/null >/dev/null 2>&1 &
pid=$!
trap 'kill $pid 2>/dev/null; wait $pid 2>/dev/null; sleep 1; rm -rf "$dir"' EXIT
sleep 1
TLS_PORT=45443 cargo test -p lcu --test fake_client -- --ignored
