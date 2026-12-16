FROM node:24-bookworm-slim AS node
FROM rust:1.97-trixie
COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=node /usr/local/lib/node_modules/corepack /usr/local/lib/node_modules/corepack
RUN node /usr/local/lib/node_modules/corepack/dist/corepack.js enable --install-directory /usr/local/bin pnpm
RUN apt-get update \
    && apt-get install -y --no-install-recommends file gcc-mingw-w64-x86-64 g++-mingw-w64-x86-64 nsis \
    && rm -rf /var/lib/apt/lists/*
RUN rustup target add x86_64-pc-windows-gnu
ENV CARGO_HOME=/build/cargo \
    CARGO_TARGET_DIR=/build/target \
    CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc \
    COREPACK_HOME=/build/corepack \
    XDG_CACHE_HOME=/build/cache
WORKDIR /build
