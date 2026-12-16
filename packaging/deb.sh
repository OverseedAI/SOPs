set -euo pipefail

package=$1
version=$(dpkg-deb -f "$package" Version)
if [[ $version != *-preview.* ]]; then
    exit 0
fi

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
dpkg-deb --raw-extract "$package" "$work/root"
sed -i 's/^\(Version: [0-9.]*\)-preview\./\1~preview./' "$work/root/DEBIAN/control"
dpkg-deb --root-owner-group --build "$work/root" "$work/updated.deb"
updated=$(dpkg-deb -f "$work/updated.deb" Version)
dpkg --compare-versions "$updated" lt "${version%-preview.*}"
mv "$work/updated.deb" "$package"
