#!/usr/bin/env bash
# Write the third-party licence notices that ship with the programs:
# `scripts/third_party.sh <output file>`. The Rust dependencies come from
# `cargo about` (settings in about.toml, layout in about.hbs); the fonts and
# icons that are not Rust crates are appended from the licence files kept
# beside them. Needs cargo-about (`cargo install cargo-about --locked --features cli`).
set -euo pipefail
cd "$(dirname "$0")/.."

out=${1:?usage: scripts/third_party.sh <output file>}

cargo about generate --workspace --locked --fail about.hbs > "$out"

append() {
  {
    printf '\n================================================================================\n'
    printf '%s\n' "$1"
    printf '================================================================================\n\n'
    cat "$2"
    printf '\n'
  } >> "$out"
}

append "Inter (the interface font), crates/loricad-ui/assets/fonts" crates/loricad-ui/assets/fonts/LICENSE-Inter.txt
append "Lucide (the icon font and icon drawings), assets/icons" assets/icons/LICENSE-Lucide.txt
append "DejaVu Sans (the text font for drawings), crates/loricad-core/assets/fonts" crates/loricad-core/assets/fonts/LICENSE-DejaVu.txt
append "SCOWL English spelling dictionaries (en-US, en-GB), crates/loricad-files/assets/dictionaries" crates/loricad-files/assets/dictionaries/LICENSE-SCOWL.txt
append "Dicollecte French (MPL-2.0) spelling dictionary (fr), crates/loricad-files/assets/dictionaries/fr" crates/loricad-files/assets/dictionaries/LICENSE-fr.txt
append "igerman98 German (GPL-2.0 or GPL-3.0; used under GPL-3.0) spelling dictionary (de), crates/loricad-files/assets/dictionaries/de" crates/loricad-files/assets/dictionaries/LICENSE-de.txt
append "Spanish (GPL-3.0, LGPL-3.0 or MPL-1.1; used under GPL-3.0) spelling dictionary (es), crates/loricad-files/assets/dictionaries/es" crates/loricad-files/assets/dictionaries/LICENSE-es.txt
append "Italian Writing Aids (GPL-3.0) spelling dictionary (it), crates/loricad-files/assets/dictionaries/it" crates/loricad-files/assets/dictionaries/LICENSE-it.txt

echo "$out"
