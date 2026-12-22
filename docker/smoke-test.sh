#!/bin/bash
# Starts an image with a fresh database, and checks that it gets healthy and answers: docker/smoke-test.sh IMAGE
set -euo pipefail

image="$1"
name="anvilpress-smoke-$$"

cleanup() {
    docker rm --force --volumes "$name-app" "$name-db" >/dev/null 2>&1 || true
    docker network rm "$name" >/dev/null 2>&1 || true
}
trap cleanup EXIT

docker network create "$name" >/dev/null
docker run --detach --name "$name-db" --network "$name" --env POSTGRES_PASSWORD=smoke postgres:18-alpine >/dev/null
docker run --detach --name "$name-app" --network "$name" \
    --env APP_KEY="$(docker run --rm "$image" key:generate --show)" \
    --env APP_URL=https://smoke.test \
    --env DATABASE_URL="postgres://postgres:smoke@$name-db:5432/postgres" \
    "$image" >/dev/null

for _ in $(seq 60); do
    state="$(docker inspect --format '{{.State.Status}} {{.State.Health.Status}}' "$name-app")"
    case "$state" in
        "running healthy")
            for path in / /admin/login; do
                docker exec "$name-app" curl --fail --silent --show-error --output /dev/null \
                    --header "Host: smoke.test" "http://127.0.0.1:8000$path"
            done
            echo "$image is healthy"
            exit 0
            ;;
        exited*) break ;;
    esac
    sleep 1
done

echo "$image didn't get healthy ($state):" >&2
docker logs "$name-app" >&2
exit 1
