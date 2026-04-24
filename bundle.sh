#!/usr/bin/env bash

set -euo pipefail

OUTPUT="${1:-archive.tar.gz}"

echo "Collecting .rs and .md files..."
echo "Output: $OUTPUT"

find . -type f \( -name "*.rs" -o -name "*.md" \) -print0 \
  | tar --null -czvf "$OUTPUT" --files-from=-

echo "Done!"
