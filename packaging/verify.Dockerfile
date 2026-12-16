FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates minisign osslsigncode file rpm && rm -rf /var/lib/apt/lists/*
WORKDIR /assets
