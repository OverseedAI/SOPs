FROM node:24-bookworm-slim AS node
FROM rust:1.97-bookworm
COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=node /usr/local/lib/node_modules/corepack /usr/local/lib/node_modules/corepack
RUN node /usr/local/lib/node_modules/corepack/dist/corepack.js enable --install-directory /usr/local/bin pnpm
RUN apt-get update && apt-get install -y --no-install-recommends libwebkit2gtk-4.1-dev libgtk-3-dev libxdo-dev libssl-dev libdbus-1-dev librsvg2-dev libayatana-appindicator3-dev rpm patchelf pkg-config file desktop-file-utils xdg-utils && rm -rf /var/lib/apt/lists/*
ENV CARGO_TARGET_DIR=/build/target PNPM_HOME=/build/pnpm APPIMAGE_EXTRACT_AND_RUN=1
WORKDIR /build/source
