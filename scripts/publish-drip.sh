#!/usr/bin/env bash
# The 1.0.0 publish drip: 19 crates in dependency order.
#
# Usage:
#   scripts/publish-drip.sh --plan          # print the order, publish nothing
#   scripts/publish-drip.sh                 # publish for real
#   GAP=180 scripts/publish-drip.sh         # custom inter-publish gap (seconds)
#
# Version: reads 1.0.0 from the workspace (Cargo.toml). Run after the
# version bump commit; the working tree must be clean and pushed.
#
# The dependency order was computed from cargo metadata (2026-12-01):
# a crate publishes only after every fresco dependency it names has
# published. crates.io applies no new-version rate limit to existing
# crate names; the gap exists to let the index settle so the next
# crate's dependency resolution sees the previous one.

set -euo pipefail
cd "$(dirname "$0")/.."

ORDER=(
  fresco-anim-kit
  fresco-audio-kit
  fresco-ecs-kit
  fresco-layout-kit
  fresco-path-kit
  fresco-phys-kit
  fresco-scene-kit
  fresco-text-kit
  fresco-paint-kit
  fresco-three-kit
  fresco-video-kit
  fresco-window-kit
  fresco-charts
  fresco-fluid-kit
  fresco-fx
  fresco-image-fx
  fresco-mesh-kit
  fresco-wave-kit
  fresco-widget-kit
)

VERSION=$(grep -m1 '^version' Cargo.toml | sed 's/version = "\(.*\)"/\1/')
GAP=${GAP:-120}
MODE=${1:---execute}

if [[ "$MODE" == "--plan" ]]; then
  echo "PLAN: 19 crates at $VERSION, gap ${GAP}s, ~$((19 * GAP / 60)) minutes total"
  i=0
  for c in "${ORDER[@]}"; do
    i=$((i + 1))
    echo "  $i. $c $VERSION"
  done
  exit 0
fi

if [[ "$VERSION" != "1.0.0" ]]; then
  echo "refusing: workspace version is $VERSION, expected 1.0.0 (bump first)"
  exit 1
fi

if [[ -n "$(git status --porcelain)" ]]; then
  echo "refusing: dirty working tree"
  exit 1
fi

echo "publishing 19 crates at $VERSION, gap ${GAP}s"
i=0
for c in "${ORDER[@]}"; do
  i=$((i + 1))
  echo "[$i/19] publishing $c $VERSION"
  already=$(curl -s -A "fresco-release/1.0" "https://crates.io/api/v1/crates/$c" |
    python3 -c "import json,sys; print(json.load(sys.stdin)['crate']['max_version'])" 2>/dev/null || echo none)
  if [[ "$already" == "$VERSION" ]]; then
    echo "  already live at $VERSION - skipping (resumable drip)"
    continue
  fi
  cargo publish -p "$c" --version "$VERSION"
  # Verify via the crates.io API before proceeding.
  sleep 10
  seen=$(curl -s -A "fresco-release/1.0" "https://crates.io/api/v1/crates/$c" |
    python3 -c "import json,sys; print(json.load(sys.stdin)['crate']['max_version'])" 2>/dev/null || echo none)
  if [[ "$seen" != "$VERSION" ]]; then
    echo "FAILED: $c shows $seen on crates.io, expected $VERSION"
    exit 1
  fi
  echo "  verified: $c $VERSION live"
  if [[ $i -lt 19 ]]; then
    sleep "$GAP"
  fi
done

echo "ALL 19 CRATES PUBLISHED AT $VERSION"
