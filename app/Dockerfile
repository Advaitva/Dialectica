FROM rust:1-bookworm AS build
WORKDIR /src
COPY . .
RUN cargo build --release --manifest-path backend/Cargo.toml
FROM debian:bookworm-slim
COPY --from=build /src/backend/target/release/backend /usr/local/bin/backend
USER nobody
CMD ["backend"]
