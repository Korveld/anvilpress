# syntax=docker/dockerfile:1

# The admin's styles and scripts...
FROM node:24-trixie-slim AS assets
WORKDIR /app
COPY package.json package-lock.json .npmrc ./
RUN --mount=type=cache,target=/root/.npm npm ci
COPY vite.config.ts tsconfig.json ./
COPY resources resources
COPY themes themes
COPY public public
RUN npm run build

# The application. Keep the version in step with rust-toolchain.toml...
FROM rust:1.100-trixie AS application
ARG TARGETARCH
WORKDIR /app
COPY Cargo.toml Cargo.lock build.rs ./
COPY crates crates
COPY src src
COPY database database
COPY resources/views resources/views
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/app/target,id=anvilpress-target-$TARGETARCH \
    cargo build --release --locked --bin anvilpress \
    && cp target/release/anvilpress /usr/local/bin/anvilpress

FROM debian:trixie-slim
LABEL org.opencontainers.image.title="AnvilPress" \
    org.opencontainers.image.description="A CMS for blogs and sites, in Rust" \
    org.opencontainers.image.source="https://github.com/Korveld/anvilpress" \
    org.opencontainers.image.licenses="AGPL-3.0-or-later"

RUN apt-get update \
    && apt-get install --yes --no-install-recommends ca-certificates curl tini \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --uid 1000 --user-group --no-create-home --home-dir /app --shell /usr/sbin/nologin anvilpress

WORKDIR /app
COPY --from=application /usr/local/bin/anvilpress /usr/local/bin/anvilpress
COPY docker/entrypoint.sh docker/healthcheck.sh /usr/local/bin/
COPY LICENSE LICENSE-EXCEPTION.md NOTICE ./
COPY resources/views resources/views
COPY themes themes
COPY --from=assets /app/public public
# Everything a site adds to the image is in here; a volume over it takes this owner...
RUN mkdir -p storage/app/media storage/app/media-sizes storage/plugins storage/themes \
    && chown -R anvilpress:anvilpress storage

# A theme or plugin put in the volume wins over the image's own; the shutdown ends within Docker's ten seconds...
ENV APP_ENV=production \
    APP_DEBUG=false \
    LOG_CHANNEL=stderr \
    DB_CONNECTION=postgres \
    SESSION_DRIVER=database \
    CACHE_STORE=database \
    QUEUE_CONNECTION=database \
    THEMES_PATHS=storage/themes,themes \
    PLUGINS_PATHS=storage/plugins \
    SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8000 \
    SERVER_SHUTDOWN_TIMEOUT=8

USER anvilpress
VOLUME /app/storage
EXPOSE 8000
HEALTHCHECK --interval=30s --timeout=5s --start-period=60s --start-interval=2s CMD ["healthcheck.sh"]
ENTRYPOINT ["tini", "--", "entrypoint.sh"]
CMD ["start"]
