#!/bin/sh
# Assemble target/Nyris.app, paquet de développement de Nyris (J6c, spec §5.8) : gpui n'envoie aucune
# notification système hors d'un paquet. Info.plist (identifiant dev.nyris.app), binaires de l'app, du
# démon, du pty-host et de la CLI côte à côte dans Contents/MacOS (l'app y cherche le démon, le démon
# la CLI des hooks), signature ad hoc. L'empaquetage complet (icône, notarisation) reste en J14.
#
# Usage : scripts/macos-dev-app.sh [--release] [--bin-dir <dossier>] [--out <dossier>]
#   --release   binaires de target/release (sinon target/debug) ;
#   --bin-dir   prend nyris-app, nyris-daemon, nyris-pty-host et nyris dans ce dossier, sans cargo ;
#   --out       dossier du paquet (défaut : target) ; <out>/Nyris.app est remplacé entier.
set -eu

if [ "$(uname -s)" != "Darwin" ]; then
    echo "macOS seulement" >&2
    exit 2
fi

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
profile=debug
bin_dir=
out="$root/target"
while [ $# -gt 0 ]; do
    case "$1" in
        --release) profile=release ;;
        --bin-dir) shift; bin_dir=${1:?--bin-dir attend un dossier} ;;
        --out) shift; out=${1:?--out attend un dossier} ;;
        *) echo "argument inconnu : $1" >&2; exit 2 ;;
    esac
    shift
done

if [ -z "$bin_dir" ]; then
    flag=
    [ "$profile" = release ] && flag=--release
    (cd "$root" && nice -n 10 cargo build -j 3 $flag \
        -p nyris-app -p nyris-daemon -p nyris-pty-host -p nyris-cli)
    bin_dir="$root/target/$profile"
fi

version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n 1)
app="$out/Nyris.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
for bin in nyris-app nyris-daemon nyris-pty-host nyris; do
    if [ ! -x "$bin_dir/$bin" ]; then
        echo "binaire absent : $bin_dir/$bin" >&2
        exit 1
    fi
    cp "$bin_dir/$bin" "$app/Contents/MacOS/$bin"
done

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key>
    <string>dev.nyris.app</string>
    <key>CFBundleName</key>
    <string>Nyris</string>
    <key>CFBundleExecutable</key>
    <string>nyris-app</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$version</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST

for bin in nyris-daemon nyris-pty-host nyris nyris-app; do
    codesign --force --sign - "$app/Contents/MacOS/$bin"
done
codesign --force --sign - "$app"
echo "$app"
