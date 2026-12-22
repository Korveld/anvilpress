# Running AnvilPress in Docker

The image [`korveld/anvilpress`](https://hub.docker.com/r/korveld/anvilpress) runs the site, its queue worker and its scheduler in one container, for amd64 and arm64. It needs a PostgreSQL 18 database and a volume, and runs the database's migrations when it starts.

| Tag | |
| --- | --- |
| `latest`, `0.1`, `0.1.0` | The latest release, the latest of a series, and one release |
| `edge` | The development branch, for trying out: its database may not move on to a release |

## In Coolify

1. In a project: **New Resource → Docker Compose Empty**, and paste [`docker/coolify.yaml`](../docker/coolify.yaml).
2. Open the **anvilpress** service and set its domain with the port the container listens on: `https://example.com:8000`. Visitors use `https://example.com`; the port only tells Coolify where to send them.
3. **Deploy**, and wait until both containers are healthy.
4. In the **Terminal** of the `anvilpress` container, make the first admin: `anvilpress user:create`. Then sign in at `/admin`.

To update, pull the new image and deploy again. Back up first.

## Settings

| Variable | |
| --- | --- |
| `APP_URL` | Required. The site's address; AnvilPress answers for no other host |
| `APP_KEY` | Required. Started without one, the container prints a new one and stops. Keep it: [what it protects](security.md#setting-up-a-production-server) |
| `DATABASE_URL` | Required. `postgres://user:password@host:5432/database` |
| `TRUSTED_PROXIES` | The reverse proxy in front, by address or network. `*` believes whoever connects, so use it only when the container's port isn't published |

[`.env.example`](../.env.example) lists the rest.

## What to keep

Everything a site adds to the image is in the volume at `/app/storage`; without a volume there, it's gone with the next update.

| Folder | |
| --- | --- |
| `app/media`, `app/media-sizes` | Uploads and their smaller copies |
| `plugins/{slug}/` | [Plugins](plugins.md) you install; restart the container to load them |
| `themes/{slug}/` | [Themes](themes.md) you install; one here wins over the image's own with the same name |

The container runs as user 1000. Docker gives a new named volume the right owner; a folder of the server mounted there needs `chown -R 1000:1000`. Back up the volume and the database together, and `APP_KEY` with them.

## Processes and commands

`anvilpress` in the container runs any command, such as `docker exec -it {container} anvilpress user:create`. To give each process a container of its own, start them with `web` (which runs the migrations), `worker` and `scheduler`, with the same settings and the same volume. When a process ends, its container stops, so let Docker restart it (`--restart unless-stopped`).
