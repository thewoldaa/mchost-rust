# syntax=docker/dockerfile:1
# mchost panel + host in one image.
#   docker compose up -d        (see docker-compose.yml)
#   docker run -d --name mchost -p 8787:8787 -p 25565:25565 -v mchost-data:/data <image>
# Then open http://<your-vps>:8787/?t=<token from `docker logs mchost`>
# and press "Install instance" in the panel (or pre-install with
# `mchost install --dir /data/instance` inside the container).

FROM rust:1-bookworm AS builder
WORKDIR /build
COPY Cargo.toml Cargo.lock build.rs ./
COPY assets ./assets
COPY src ./src
RUN cargo build --release --locked \
    && cp target/release/mchost /usr/local/bin/mchost

FROM eclipse-temurin:25-jdk AS modbuilder
WORKDIR /mod
COPY mods/mchost-core ./
RUN chmod +x gradlew \
    && ./gradlew build --console=plain -q \
    && cp "$(ls build/libs/mchost-core-*.jar | grep -v sources | head -n 1)" /opt/mchost-core.jar

FROM eclipse-temurin:25-jre
LABEL org.opencontainers.image.title="mchost" \
      org.opencontainers.image.description="Lightweight Minecraft Fabric hosting: installer + web panel + server process" \
      org.opencontainers.image.source="https://github.com/thewoldaa/mchost-rust"

COPY --from=builder /usr/local/bin/mchost /usr/local/bin/mchost
COPY --from=modbuilder /opt/mchost-core.jar /opt/mchost-core.jar
ENV MCHOST_CORE_JAR=/opt/mchost-core.jar

# Default instance lives here; mount a volume like `-v mchost-data:/data`.
RUN mkdir -p /data/instance
VOLUME ["/data"]
EXPOSE 8787 25565

HEALTHCHECK --interval=30s --timeout=5s --retries=3 \
    CMD bash -c 'exec 3<>/dev/tcp/127.0.0.1/8787 && printf "GET / HTTP/1.0\r\n\r\n" >&3 && grep -qi mchost <&3' || exit 1

ENTRYPOINT ["mchost", "ui", "--dir", "/data/instance", "--port", "8787", "--bind", "0.0.0.0"]
