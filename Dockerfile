FROM oven/bun:1.4.0-slim AS web
WORKDIR /web
COPY web/package.json web/bun.lock web/bunfig.toml ./
RUN bun install --frozen-lockfile
COPY web ./
RUN bun --bun run build

FROM rust:1.99.0-slim-trixie AS server
WORKDIR /raff
COPY server server
COPY --from=web /web/build web/build
# The two caches make the second build much faster. They are not part of the result. Cargo only
# compares times, so everything of ours gets a new one: an older version must not reuse a newer one.
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/raff/server/target \
    find server web/build -path server/target -prune -o -type f -exec touch {} + && \
    cd server && cargo build --release --locked --bin raff && cp target/release/raff /usr/local/bin/
RUN mkdir /data

# Nothing but the program: no shell, no package manager, not root.
FROM gcr.io/distroless/cc-debian13:nonroot
COPY --from=server /usr/local/bin/raff /usr/local/bin/
COPY --from=server --chown=nonroot:nonroot /data /data
ENV RAFF__DATA=/data
VOLUME /data
EXPOSE 8480
HEALTHCHECK --interval=30s --start-interval=1s --start-period=60s CMD ["raff", "health"]
CMD ["raff"]
