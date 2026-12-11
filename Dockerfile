# Build
FROM rust:1-slim-bookworm AS build
# Railway provides the /data volume (no VOLUME line: Railway rejects it)
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY static ./static
COPY data ./data
RUN cargo build --release

# Run
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends tzdata ca-certificates && rm -rf /var/lib/apt/lists/*
ENV TZ=Europe/London DATABASE_PATH=/data/precepts.db PORT=8080
COPY --from=build /app/target/release/precepts-trainer /usr/local/bin/precepts-trainer
EXPOSE 8080
CMD ["precepts-trainer"]
