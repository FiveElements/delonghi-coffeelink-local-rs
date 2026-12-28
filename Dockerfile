# syntax=docker/dockerfile:1

FROM node:26-trixie-slim AS interface
WORKDIR /src/app
COPY app/package.json app/package-lock.json app/.npmrc ./
RUN npm ci --no-audit --no-fund
COPY app/ ./
RUN npm run build

# Même version que rust-toolchain.toml, absent d'ici : rustup retéléchargerait une chaîne complète.
FROM rust:1.100-slim-trixie AS serveur
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates/ crates/
COPY app/ app/
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/src/target \
    cargo build --release --locked -p coffeelink && cp target/release/coffeelink /coffeelink

FROM debian:trixie-slim
WORKDIR /app
ENV APP_ENV=production APP_DEBUG=false APP_LOCALE=fr APP_FALLBACK_LOCALE=fr \
    LOG_CHANNEL=stderr LOG_LEVEL=info SESSION_DRIVER=cookie CACHE_STORE=memory \
    SERVER_HOST=0.0.0.0 SERVER_PORT=8000 COFFEELINK_DEVICE_PORT=3000 DATA_DIR=/data
COPY --from=serveur /coffeelink /usr/local/bin/coffeelink
COPY app/resources/views/ resources/views/
COPY app/public/ public/
COPY --from=interface /src/app/public/build/ public/build/
# La base contient les clés LAN : elle vit dans un volume, jamais dans l'image.
RUN mkdir -p storage /data && chown 1000:1000 storage /data
VOLUME /data
USER 1000:1000
EXPOSE 8000 3000
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD ["bash", "-c", "exec 3<>/dev/tcp/127.0.0.1/8000 && printf 'GET /up HTTP/1.0\\r\\nHost: localhost\\r\\n\\r\\n' >&3 && head -n1 <&3 | grep -q ' 200 '"]
CMD ["coffeelink"]
