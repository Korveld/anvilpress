#!/bin/bash
# Starts AnvilPress in a container:
#
#   start      the site, the queue worker and the scheduler, after the database's migrations (the default)
#   web, worker, scheduler
#              one of them, for a container each; `web` runs the migrations
#   anything else is a command of AnvilPress, such as `user:create`
set -euo pipefail

fail() {
    echo "anvilpress: $*" >&2
    exit 1
}

check() {
    if [ -z "${APP_KEY:-}" ]; then
        fail "APP_KEY is not set. Here is a new one; keep it, since sessions and two-factor secrets need it:
APP_KEY=$(anvilpress key:generate --show)"
    fi
    [ -n "${DATABASE_URL:-}" ] || fail "DATABASE_URL is not set, such as postgres://user:password@host:5432/database"
    [ -n "${APP_URL:-}" ] || fail "APP_URL is not set: the site's address, such as https://example.com"
    [ -w storage ] || fail "can't write to /app/storage: its volume must belong to user 1000"
    mkdir -p storage/app/media storage/app/media-sizes storage/plugins storage/themes
}

# The database may still be starting, so a failure is tried again for a while...
migrate() {
    local attempt
    for attempt in 1 2 3 4 5 6 7 8 9 10; do
        if anvilpress migrate --force; then
            return
        fi
        [ "$attempt" -lt 10 ] || break
        echo "anvilpress: the migrations didn't run; trying again in 3 seconds" >&2
        sleep 3
    done
    fail "the migrations didn't run"
}

# Runs the three together. When one ends, so do the others and the container, which Docker then restarts...
all() {
    local stopping=false status=0
    trap 'stopping=true; kill -TERM $(jobs -p) 2>/dev/null || true' TERM INT

    anvilpress serve &
    anvilpress queue:work &
    anvilpress schedule:work &

    wait -n || status=$?
    if [ "$stopping" = false ]; then
        echo "anvilpress: a process ended with status $status; stopping the others" >&2
        [ "$status" -ne 0 ] || status=1
        kill -TERM $(jobs -p) 2>/dev/null || true
    else
        status=0
    fi
    wait || true
    exit "$status"
}

case "${1:-start}" in
    start) check; migrate; all ;;
    web) check; migrate; exec anvilpress serve ;;
    worker) check; exec anvilpress queue:work ;;
    scheduler) check; exec anvilpress schedule:work ;;
    *) exec anvilpress "$@" ;;
esac
