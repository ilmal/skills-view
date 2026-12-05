# Two images from one build graph. From the repo root:
#   docker build --target demo   -t skills-view-demo   .   # public landing + demo, no host data
#   docker build --target server -t skills-view-server .   # private workspace on live data
#
# Stage 1 builds the Solid app (Tailwind also scans server/src/view for the
# maud pages), stage 2 the Rust binaries. The demo runtime is distroless. The
# server runtime is debian-slim with git: the analysis store reads run commits
# from `git log` trailers, and skills-view-mcp commits findings.

FROM node:22.23-alpine AS web
WORKDIR /src
COPY package.json package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY tsconfig.json ./
COPY web/index.html web/vite.config.ts ./web/
COPY web/src ./web/src
COPY server/src/view ./server/src/view
RUN npm run build

FROM rust:1.100-slim-bookworm AS rust
WORKDIR /src/server
COPY server/Cargo.toml server/Cargo.lock ./
COPY server/src ./src
COPY web/demo ../web/demo
RUN cargo build --release --locked --bins

FROM gcr.io/distroless/cc-debian12:nonroot AS demo
COPY --from=web /src/web/dist /app/web
COPY --from=rust /src/server/target/release/skills-view-demo /app/skills-view-demo
ENV WEB_DIR=/app/web BIND=0.0.0.0:8080
EXPOSE 8080
USER 65532:65532
ENTRYPOINT ["/app/skills-view-demo"]

FROM debian:bookworm-slim AS server
RUN apt-get update \
 && apt-get install -y --no-install-recommends git ca-certificates \
 && rm -rf /var/lib/apt/lists/* \
 && git config --system safe.directory '*'
COPY --from=web /src/web/dist /app/web
COPY --from=rust /src/server/target/release/skills-view-server /app/skills-view-server
COPY --from=rust /src/server/target/release/skills-view-mcp /app/skills-view-mcp
COPY --from=rust /src/server/target/release/skills-doctor /app/skills-doctor
ENV WEB_DIR=/app/web BIND=0.0.0.0:8080 SKILLS_REPO=/skills-repo SKILLS_DATA=/data CC_PROJECTS=/cc-projects
EXPOSE 8080
USER 65532:65532
ENTRYPOINT ["/app/skills-view-server"]
