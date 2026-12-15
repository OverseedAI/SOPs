set -euo pipefail
mkdir -p /build/source /build/packages
cd /project
tar cf - Cargo.toml Cargo.lock crates src-tauri/{Cargo.toml,build.rs,capabilities,icons,src,tauri.conf.json} src index.html docs/brand/sops.svg package.json pnpm-lock.yaml pnpm-workspace.yaml .npmrc vite.config.ts tsconfig.json LICENSE | tar xf - -C /build/source
cd /build/source
pnpm install --frozen-lockfile
pnpm desktop --bundles deb,rpm
pnpm cli
cp /build/target/release/bundle/{deb/*.deb,rpm/*.rpm} /build/target/release/sopsctl /build/packages/
