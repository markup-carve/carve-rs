#!/bin/sh
# Packages carve as a downstream receives it (`cargo package`), unpacks the
# tarball in a scratch dir and runs consumer-smoke against the unpacked crate.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
work=${1:-$(mktemp -d)}
target=${CARGO_TARGET_DIR:-$here/target}
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/Cargo.toml" | head -n 1)
cd "$here"
cargo package --quiet --allow-dirty --no-verify
mkdir -p "$work/unpacked" "$work/consumer/src"
tar -xzf "$target/package/carve-lang-$version.crate" -C "$work/unpacked"
cp consumer-smoke/src/*.rs "$work/consumer/src/"
sed "s|path = \"..\"|path = \"$work/unpacked/carve-lang-$version\"|" consumer-smoke/Cargo.toml > "$work/consumer/Cargo.toml"
cd "$work/consumer"
cargo run --quiet
# The engine modules and 0.1 root calls stay private to the package: each
# import below must be refused in a downstream crate.
mkdir -p "$work/leak/src"
sed 's/carve-consumer-smoke/carve-leak-check/' "$work/consumer/Cargo.toml" > "$work/leak/Cargo.toml"
leaks='ast block html include inline lint options reader resolve snippet source tree render tree_json Arena api::ast::wire api::ast::arena api::ast::ArenaNode'
: > "$work/leak/src/main.rs"
for path in $leaks; do
    echo "#[allow(unused_imports)] use carve::$path;" >> "$work/leak/src/main.rs"
done
echo 'fn main() {}' >> "$work/leak/src/main.rs"
cd "$work/leak"
if cargo check --quiet --color never 2> "$work/leak/errors.txt"; then
    echo "consumer-smoke: engine internals are importable downstream" >&2
    exit 1
fi
found=$(grep -cE '^error\[E0(432|603)\]' "$work/leak/errors.txt" || true)
expected=$(echo $leaks | wc -w)
if [ "$found" -ne "$expected" ]; then
    cat "$work/leak/errors.txt" >&2
    echo "consumer-smoke: expected $expected refused imports, got $found" >&2
    exit 1
fi
