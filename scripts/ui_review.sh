#!/usr/bin/env bash
# Build UI review material: real-window screenshots, animated GIFs of every
# animation preview scenario, and a contact sheet per scenario.
# Usage: scripts/ui_review.sh <path-to-binary> <output-dir>   (needs a display, e.g. xvfb-run)
set -euo pipefail
bin=${1:?binary}
out=${2:?output directory}
rm -rf "$out"
mkdir -p "$out/screenshots" "$out/animations" "$out/contact-sheets"
export GDK_BACKEND=x11 GSK_RENDERER=cairo GSETTINGS_BACKEND=memory
timeout 120 "$bin" --ui-tour "$out/screenshots"
frames=$(mktemp -d)
timeout 300 "$bin" --preview-frames "$frames"
for dir in "$frames"/*/; do
  name=$(basename "$dir")
  convert -delay 4 -loop 0 "$dir"/f*.png -layers Optimize "$out/animations/$name.gif"
  # Six evenly spaced frames side by side for a quick static look.
  mapfile -t all < <(ls "$dir"/f*.png)
  n=${#all[@]}
  pick=()
  for i in 0 1 2 3 4 5; do pick+=("${all[$(( i * (n - 1) / 5 ))]}"); done
  convert "${pick[@]}" -resize 50% +append "$out/contact-sheets/$name.png"
done
rm -rf "$frames"
{
  echo "## UI review material"
  echo
  echo "Download the **ui-review** artifact from this run."
  echo
  echo "- screenshots: $(ls "$out/screenshots" | wc -l) real-window captures"
  echo "- animations: $(ls "$out/animations" | grep -vc '^settings-') GIFs (scenario × default/smooth/bouncy profile)"
  echo "- settings previews: $(ls "$out/animations" | grep -c '^settings-') GIFs (animations/settings-*.gif: simulated before → after per visual setting)"
  echo "- contact-sheets: six-frame strips of each animation"
} > "$out/SUMMARY.md"
cat "$out/SUMMARY.md"
