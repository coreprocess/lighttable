# The Lighttable server with the web app. Build with the repository as context:
#   docker build -t lighttable .
#
# The versions match toolchain.env.
FROM node:24.14.1-bookworm-slim AS web
WORKDIR /src/ts
RUN npm install --global pnpm@10.33.0
COPY ts/pnpm-lock.yaml ./
RUN pnpm fetch
COPY ts ./
RUN pnpm install --frozen-lockfile --offline && pnpm --filter @this/lighttable-app build

FROM rust:1.98.0-bookworm AS server
WORKDIR /src
COPY db db
COPY rs rs
RUN cd rs && cargo build --release --locked -p lighttable-server

FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=server /src/rs/target/release/lighttable /usr/local/bin/lighttable
COPY --from=web /src/ts/app/dist /srv/web
ARG LIGHTTABLE_VERSION=dev
ENV LIGHTTABLE_VERSION=$LIGHTTABLE_VERSION LISTEN=0.0.0.0:8080 WEB_DIR=/srv/web
USER 65532:65532
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/lighttable"]
