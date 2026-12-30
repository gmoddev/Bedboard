FROM rust:1.98-slim-bookworm AS build
WORKDIR /project
COPY Cargo.toml Cargo.lock ./
COPY Desktop/Cargo.toml Desktop/
COPY Desktop/NativeAppKit/Cargo.toml Desktop/NativeAppKit/
COPY Desktop/NativeAppKit/src/lib.rs Desktop/NativeAppKit/src/
COPY Shared/Cargo.toml Shared/
COPY Shared/src/*.rs Shared/src/
COPY Shared/src/Stats/*.rs Shared/src/Stats/
COPY Backend/Cargo.toml Backend/
COPY Backend/src/*.rs Backend/src/*.lua Backend/src/
COPY Backend/migrations/*.sql Backend/migrations/
ARG BUILD_JOBS=2
RUN --mount=type=cache,id=bedboard-registry,target=/usr/local/cargo/registry \
    --mount=type=cache,id=bedboard-linux-release,target=/project/target \
    cargo build --release --locked --jobs "$BUILD_JOBS" -p bedboard-backend && \
    cp /project/target/release/bedboard-backend /gateway

FROM debian:bookworm-slim
COPY --from=build /gateway /usr/local/bin/bedboard
USER 10001:10001
ENTRYPOINT ["/usr/local/bin/bedboard"]
