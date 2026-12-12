#!/usr/bin/env bash
set -e

EXAMPLE="${1:-02_platformer}"
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
UBE_BIN="${DIR}/../bin/ube"

# Normalize example path/name. Supports both top-level names (`02_platformer`)
# and nested suites (`camera/01_first_person`, `lighting/02_colored_studio_rig`).
REL="${EXAMPLE#examples/}"
REL="${REL%/}"
if [ -d "${DIR}/examples/${REL}" ]; then
    EXAMPLE_DIR="${DIR}/examples/${REL}"
elif [ -d "${DIR}/examples/$(basename "${EXAMPLE}")" ]; then
    EXAMPLE_DIR="${DIR}/examples/$(basename "${EXAMPLE}")"
else
    echo "Error: example '${EXAMPLE}' not found under ${DIR}/examples/"
    echo "Available examples:"
    (cd "${DIR}/examples" && find . -mindepth 1 -maxdepth 2 -name main.ube -printf '%h\n' | sed 's|^\./||' | sort)
    exit 1
fi

NAME="$(basename "${EXAMPLE_DIR}")"
WASM="${DIR}/${NAME}.wasm"

echo "==> Building ${NAME}..."
"${UBE_BIN}" build "${EXAMPLE_DIR}/main.ube" --target=wasi2 -o "${WASM}"

echo "==> Running ${NAME} with groot-host..."
if [ -d "${EXAMPLE_DIR}/assets" ]; then
    export GROOT_ASSET_DIR="${EXAMPLE_DIR}/assets"
fi
cargo run --manifest-path "${DIR}/host/Cargo.toml" -- "${WASM}"
