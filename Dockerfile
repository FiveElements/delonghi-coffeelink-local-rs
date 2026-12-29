# syntax=docker/dockerfile:1

# Les étapes de compilation tournent sur l'architecture de la machine qui construit : l'image arm64
# est compilée par croisement, sans émulation.
FROM --platform=$BUILDPLATFORM node:26-trixie-slim AS interface
WORKDIR /src/app
COPY app/package.json app/package-lock.json app/.npmrc ./
RUN npm ci --no-audit --no-fund
COPY app/ ./
RUN npm run build

# Même version que rust-toolchain.toml, absent d'ici : rustup retéléchargerait une chaîne complète.
FROM --platform=$BUILDPLATFORM rust:1.100-slim-trixie AS serveur
ARG TARGETARCH
RUN case "$TARGETARCH" in \
      amd64) cible=x86_64-unknown-linux-gnu paquet=gcc-x86-64-linux-gnu ;; \
      arm64) cible=aarch64-unknown-linux-gnu paquet=gcc-aarch64-linux-gnu ;; \
      *) echo "architecture non prévue : $TARGETARCH" >&2; exit 1 ;; \
    esac \
 && apt-get update && apt-get install -y --no-install-recommends "$paquet" libc6-dev-"$TARGETARCH"-cross \
 && rm -rf /var/lib/apt/lists/* && rustup target add "$cible" && echo "$cible" > /cible
ENV CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc \
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
    CC_x86_64_unknown_linux_gnu=x86_64-linux-gnu-gcc \
    CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc
WORKDIR /src
# Les dépendances d'abord, contre des sources vides : cette couche ne change qu'avec les Cargo.*, et
# le cache de la CI la garde, alors qu'il ne garde pas un montage de `target`.
COPY Cargo.toml Cargo.lock ./
COPY app/Cargo.toml app/
COPY crates/coffeelink-core/Cargo.toml crates/coffeelink-core/
COPY crates/coffeelink-runtime/Cargo.toml crates/coffeelink-runtime/
COPY crates/coffeelink-store/Cargo.toml crates/coffeelink-store/
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    for d in app crates/*; do mkdir -p "$d/src" && touch "$d/src/lib.rs"; done \
 && echo 'fn main() {}' > app/src/main.rs \
 && cargo build --release --locked -p coffeelink --target "$(cat /cible)"
COPY crates/ crates/
COPY app/src/ app/src/
# Montré par la page Système. Sans lui (compilation à la main), la page ne donne que la version.
# Déclaré après les dépendances : un nouveau commit ne doit pas les recompiler.
ARG COFFEELINK_COMMIT=
# Cargo compare les dates : les vraies sources doivent paraître plus récentes que les vides.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    find app crates -name '*.rs' -exec touch {} + \
 && cargo build --release --locked -p coffeelink --target "$(cat /cible)" \
 && cp "target/$(cat /cible)/release/coffeelink" /coffeelink && mkdir /vide

FROM debian:trixie-slim
WORKDIR /app
ENV APP_ENV=production APP_DEBUG=false APP_LOCALE=fr APP_FALLBACK_LOCALE=fr \
    LOG_CHANNEL=stderr LOG_LEVEL=info SESSION_DRIVER=cookie CACHE_STORE=memory \
    SERVER_HOST=0.0.0.0 SERVER_PORT=8000 COFFEELINK_DEVICE_PORT=3000 DATA_DIR=/data
COPY --from=serveur /coffeelink /usr/local/bin/coffeelink
COPY app/resources/views/ resources/views/
COPY app/public/ public/
COPY --from=interface /src/app/public/build/ public/build/
COPY --from=serveur --chown=1000:1000 /vide/ storage/
# La base contient les clés LAN : elle vit dans un volume, jamais dans l'image.
COPY --from=serveur --chown=1000:1000 /vide/ /data/
VOLUME /data
USER 1000:1000
EXPOSE 8000 3000
# Pas /up : il répond tant que le processus vit, même quand la machine ne peut plus entrer.
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD ["bash", "-c", "exec 3<>/dev/tcp/127.0.0.1/8000 && printf 'GET /api/health HTTP/1.0\\r\\nHost: localhost\\r\\n\\r\\n' >&3 && head -n1 <&3 | grep -q ' 200 '"]
CMD ["coffeelink"]
