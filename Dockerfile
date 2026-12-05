# Two images from one build graph. From the repo root:
#   docker build --target demo   -t skills-view-demo   .   # public landing + demo, no host data
#   docker build --target server -t skills-view-server .   # private workspace on live data
#
# Stage 1 builds the browser assets: the Solid app, and the CSS and script of
# the server-rendered pages (Tailwind scans server/src/view). Stage 2 builds
# the Rust binaries. Both runtimes are distroless and run as non-root, with no
# shell and no package manager. The server image adds exactly one tool, the git
# binary and the two libraries it links, so it can read skill change dates and
# analysis run commits from history. It ships no analysis writer
# (skills-view-mcp): agents run on a local harness, never in this image.

FROM node:22.23-alpine AS web
WORKDIR /src
COPY package.json package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY tsconfig.json ./
COPY web/index.html web/vite.config.ts web/copy-fonts.ts ./web/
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

# git, read-only use only: no shell exists in the runtime, so hooks, aliases and
# pagers that spawn one cannot run.
FROM debian:bookworm-slim AS git
RUN apt-get update \
 && apt-get install -y --no-install-recommends git \
 && mkdir -p /out/usr/bin /out/etc \
 && cp /usr/bin/git /out/usr/bin/git \
 && for l in $(ldd /usr/bin/git | awk '/=> \//{print $3}' | grep -E 'libpcre2-8|libz'); do \
      d="/out/usr/lib/$(basename "$(dirname "$l")")"; mkdir -p "$d"; cp -L "$l" "$d/"; done \
 && printf '[safe]\n\tdirectory = *\n[core]\n\tpager = \n\thooksPath = /dev/null\n[protocol]\n\tallow = never\n' > /out/etc/gitconfig

FROM gcr.io/distroless/cc-debian12:nonroot AS server
COPY --from=git /out/ /
COPY --from=web /src/web/dist /app/web
COPY --from=rust /src/server/target/release/skills-view-server /app/skills-view-server
COPY --from=rust /src/server/target/release/skills-doctor /app/skills-doctor
ENV WEB_DIR=/app/web BIND=0.0.0.0:8080 SKILLS_REPO=/skills-repo SKILLS_DATA=/data CC_PROJECTS=/cc-projects \
    GIT_TERMINAL_PROMPT=0
EXPOSE 8080
USER 65532:65532
ENTRYPOINT ["/app/skills-view-server"]
