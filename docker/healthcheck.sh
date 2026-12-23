#!/bin/bash
# In production AnvilPress answers only for the host in APP_URL, so that's the one to ask for...
set -euo pipefail

host="${APP_URL#*://}"
host="${host%%/*}"

exec curl --fail --silent --show-error --output /dev/null --max-time 4 \
    --header "Host: $host" "http://127.0.0.1:${SERVER_PORT:-8000}/up"
