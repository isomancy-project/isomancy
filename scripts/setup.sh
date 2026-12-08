#!/usr/bin/env bash

set -euo pipefail

if ! command -v cargo >/dev/null; then
    echo "error: cargo was not found. Install Rust from https://rustup.rs" >&2
    exit 1
fi

ISOMANCY_INSTALL_PACKAGE=$(cargo install --list | awk '/^[^ ]/ { package = $1 } /^ +isomancy$/ { print package }')
if [ -n "$ISOMANCY_INSTALL_PACKAGE" ] && [ "$ISOMANCY_INSTALL_PACKAGE" != "isomancy-cli" ]; then
    echo "Another package ($ISOMANCY_INSTALL_PACKAGE) already installs isomancy. Uninstall it first:" >&2
    echo "  cargo uninstall $ISOMANCY_INSTALL_PACKAGE" >&2
    exit 1
fi

INSTALL_DIR="${CARGO_INSTALL_ROOT:-${CARGO_HOME:-$HOME/.cargo}}/bin"
SCRIPT_DIR=$(dirname "$(realpath "$0")")
cargo install --path "$SCRIPT_DIR/../cli/" --locked

FOUND=$(command -v isomancy || true)
if [ "$FOUND" != "$INSTALL_DIR/isomancy" ]; then
    if [ -z "$FOUND" ]; then
        echo "isomancy was installed to $INSTALL_DIR, which is not on PATH. To add it, run:" >&2
    else
        echo "Another isomancy comes first on PATH: $FOUND. To use the new one, run:" >&2
    fi
    # shellcheck disable=SC2016 # $PATH is meant for the user's shell, not expanded here.
    printf '  export PATH=%q:"$PATH"\n' "$INSTALL_DIR" >&2
fi

echo "
Next steps: create a game in a new directory, or make the current directory one:

  isomancy new <game>
  isomancy init

To use this copy of the engine instead of the released one, add:"
printf '  --engine-path %q\n\n' "$(realpath "$SCRIPT_DIR/..")"
