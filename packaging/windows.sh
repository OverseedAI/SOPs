set -euo pipefail

target=x86_64-pc-windows-gnu
release_dir="$CARGO_TARGET_DIR/$target/release"
packages_dir=/build/packages
source_dir=$(mktemp -d /build/source.XXXXXX)
trap 'rm -rf -- "$source_dir"' EXIT

cd /project
tar cf - Cargo.toml Cargo.lock crates src-tauri/{Cargo.toml,build.rs,capabilities,icons,src,tauri.conf.json} src index.html docs/brand/sops.svg package.json pnpm-lock.yaml pnpm-workspace.yaml .npmrc vite.config.ts tsconfig.json LICENSE | tar xf - -C "$source_dir"

cd "$source_dir"
cargo build --locked --release --target "$target" -p sopsctl
mkdir -p "$packages_dir"
cp "$release_dir/sopsctl.exe" "$packages_dir/"

pnpm install --frozen-lockfile --store-dir /build/pnpm-store
touch .installer-build-started
pnpm desktop --ci --target "$target" --bundles nsis -- --locked

mapfile -d '' installers < <(find "$release_dir/bundle/nsis" -maxdepth 1 -type f -name '*-setup.exe' -newer .installer-build-started -print0)
if (( ${#installers[@]} != 1 )); then
    echo "Expected one new NSIS installer in $release_dir/bundle/nsis" >&2
    exit 1
fi
cp "${installers[0]}" "$packages_dir/"
