FROM rust:1.89-bookworm AS builder

WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY docs/release/v0.6/evidence ./docs/release/v0.6/evidence

RUN cargo build --release --locked -p skill-router

FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=builder /app/target/release/skill-router /usr/local/bin/skill-router

LABEL org.opencontainers.image.source="https://github.com/callmetechnophile/skills"
LABEL org.opencontainers.image.description="Skill Router CLI — deterministic task triage, skill catalogue indexing, hybrid retrieval, and lifecycle management"
LABEL org.opencontainers.image.licenses="Apache-2.0"

ENTRYPOINT ["skill-router"]
CMD ["--help"]
