set -euo pipefail

release_dir="$CARGO_TARGET_DIR/release"
packages_dir=/build/packages
source_dir=$(mktemp -d /build/source.XXXXXX)
trap 'rm -rf -- "$source_dir"' EXIT

cd /project
tar cf - Cargo.toml Cargo.lock crates src-tauri/{Cargo.toml,build.rs,capabilities,icons,src,tauri.conf.json} src index.html docs/brand/sops.svg package.json pnpm-lock.yaml pnpm-workspace.yaml .npmrc vite.config.ts tsconfig.json LICENSE | tar xf - -C "$source_dir"

cd "$source_dir"
pnpm install --frozen-lockfile --store-dir /build/pnpm-store
touch .installer-build-started
pnpm desktop --ci --bundles deb,rpm,appimage --config '{"bundle":{"createUpdaterArtifacts":false}}' -- --locked
cargo build --release --locked -p sopsctl
mkdir -p "$packages_dir"
for kind in deb rpm appimage; do
    extension=$kind
    if [[ $kind == appimage ]]; then
        extension=AppImage
    fi
    mapfile -d '' packages < <(find "$release_dir/bundle/$kind" -maxdepth 1 -type f -name "*.$extension" -newer .installer-build-started -print0)
    if (( ${#packages[@]} != 1 )); then
        echo "Expected one new $kind package in $release_dir/bundle/$kind" >&2
        exit 1
    fi
    if [[ $kind == deb ]]; then
        bash /project/packaging/deb.sh "${packages[0]}"
    fi
    cp "${packages[0]}" "$packages_dir/"
done
cp "$release_dir/sopsctl" "$packages_dir/"
