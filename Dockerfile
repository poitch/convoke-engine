# The rules server in a container:
#
#   docker build -t convoke-engine .
#   docker run -p 127.0.0.1:17200:17200 -v convoke-engine:/var/lib/convoke-engine convoke-engine
#
# The volume holds the games that are on, so that they are still there after a restart. The README
# has the commands for several engines behind a router.
#
# XMage's Java is fetched from its own repository at the version in `xmage.version`. It is read as
# it is; no Java is installed or run.
FROM rust:1-slim-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock build.rs xmage.version ./
COPY src src
COPY cards cards
RUN cargo build --release --locked

FROM debian:bookworm-slim AS xmage
RUN apt-get update && apt-get install -y --no-install-recommends git ca-certificates && rm -rf /var/lib/apt/lists/*
COPY xmage.version /tmp/
COPY scripts/sources /tmp/
RUN /tmp/sources /opt/xmage "$(cat /tmp/xmage.version)" && rm -rf /opt/xmage/.git /opt/xmage/Mage.Tests

FROM debian:bookworm-slim
COPY --from=build /src/target/release/convoke-engine /usr/local/bin/
COPY --from=xmage /opt/xmage /opt/xmage
COPY LICENSE-MIT LICENSE-APACHE NOTICE /usr/share/doc/convoke-engine/
# It listens on all of the container's addresses, or nothing it publishes would work. So whatever shares a
# Docker network with it can reach it too: set ENGINE_KEY where that is more than your own server.
ENV XMAGE_SRC=/opt/xmage BRIDGE_HOST=0.0.0.0 BRIDGE_PORT=17200 ENGINE_DIARY=/var/lib/convoke-engine
RUN install -d -o nobody -m 700 /var/lib/convoke-engine
VOLUME /var/lib/convoke-engine
EXPOSE 17200
# Every move is written down as it comes, so being killed loses nothing, and there is no wait.
STOPSIGNAL SIGKILL
USER nobody
HEALTHCHECK --start-period=30s CMD ["convoke-engine", "status"]
CMD ["convoke-engine", "serve"]
