# Two images from one build graph. From the repo root:
#   docker build --target demo   -t skills-view-demo   .   # public landing + demo, no host data
#   docker build --target server -t skills-view-server .   # private workspace on live data
#
# Stage 1 builds the browser assets (Tailwind scans server/src for classes),
# stage 2 the Rust binaries, and each runtime is distroless with one binary.

FROM node:22.23-alpine AS web
WORKDIR /src
COPY package.json package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY tsconfig.json ./
COPY web/src ./web/src
COPY web/copy-fonts.mjs ./web/
COPY server/src ./server/src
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

FROM gcr.io/distroless/cc-debian12:nonroot AS server
COPY --from=web /src/web/dist /app/web
COPY --from=rust /src/server/target/release/skills-view-server /app/skills-view-server
COPY --from=rust /src/server/target/release/skills-doctor /app/skills-doctor
ENV WEB_DIR=/app/web BIND=0.0.0.0:8080 SKILLS_REPO=/skills-repo SKILLS_DATA=/data CC_PROJECTS=/cc-projects
EXPOSE 8080
USER 65532:65532
ENTRYPOINT ["/app/skills-view-server"]
