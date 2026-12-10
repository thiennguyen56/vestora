FROM rust:1.94-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY apps/api ./apps/api
COPY crates ./crates
COPY migrations ./migrations
RUN cargo build --locked --release -p vestora-api

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=build /app/target/release/vestora-api /usr/local/bin/vestora-api
EXPOSE 8080
CMD ["vestora-api"]
