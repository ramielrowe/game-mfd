#!/bin/bash
# Writes down the licenses of all that is in the program for Windows. They have to go along
# with every copy of it.
#
#   tools/licenses.sh > LICENSES.txt
#
# The packages have to be there already, as after a build. The same text is there only once.
set -euo pipefail
export LC_ALL=C
cd "$(dirname "$0")/.."
cargo=${CARGO_HOME:-$HOME/.cargo}
cargo=${cargo//\\//}

show() {
    printf '\n%s\n' "$(printf '=%.0s' {1..80})"
    printf '%s\n' "$1"
    printf '%s\n\n' "$(printf '=%.0s' {1..80})"
}

echo "game-mfd and what it is made of. It is unofficial and independent, and neither endorsed"
echo "nor supported by Roberts Space Industries or Cloud Imperium Games."
show "game-mfd"
cat LICENSE
for font in assets/fonts/*-OFL.txt; do
    show "The font $(basename "$font" -OFL.txt)"
    cat "$font"
done

declare -A seen
# Each line is: name version source~license. Luau comes as something that is only needed to build,
# but it is in the program too.
tree() {
    cargo tree --locked --target x86_64-pc-windows-msvc --prefix none --format '{p}~{l}' "$@"
}
packages=$({ tree -e normal; tree -e normal,build | grep '^luau'; } | sed 's/ (\*)$//' | sort -u)
while IFS='~' read -r package license; do
    read -r name version source <<< "$package"
    [ "$name" != game-mfd ] || continue
    if [[ $source == *starcitizen-sdk* ]]; then
        # All of it has the license at the top.
        revision=${source##*#}
        folder=$(ls -d "$cargo"/git/checkouts/starcitizen-sdk-*/"${revision:0:7}" | head -n 1)
        name="Star Citizen SDK" license="Star Citizen Developer Terms and Licence"
        files=$(ls "$folder/LICENSE" "$folder/NOTICE")
    else
        folder=$(ls -d "$cargo"/registry/src/*/"$name-${version#v}" | head -n 1)
        files=$(find "$folder" -maxdepth 3 -type f \( -iname 'license*' -o -iname 'licence*' \
            -o -iname 'copying*' -o -iname 'notice*' -o -iname 'unlicense*' \
            -o -iname 'copyright*' \) ! -name '*.rs' | sort)
    fi
    key="$name $version"
    [ -z "${seen[$key]:-}" ] || continue
    seen[$key]=yes
    show "$name $version, $license"
    [ -n "$files" ] || echo "The package has no file with its license."
    while read -r file; do
        [ -n "$file" ] || continue
        sum=$(tr -d '\r' < "$file" | md5sum)
        if [ -n "${seen[$sum]:-}" ]; then
            echo "$(basename "$file"): the same as in ${seen[$sum]}"
        else
            seen[$sum]="$name $version"
            tr -d '\r' < "$file"
            echo
        fi
    done <<< "$files"
done <<< "$packages"
