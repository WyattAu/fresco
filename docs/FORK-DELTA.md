# FORK-DELTA: fresco-phase3 retirement archive

Owner: WyattAu estate ops · Date: 2026-12-04 · Council: D4 (2026-12-04) — archive the fork diff with a named owner before retiring the fork.

## Verdict

The fork is effectively empty. Of its 11 local branches, 10 are fully contained in upstream `main` (0 fork-only commits each). Exactly **one** commit is fork-only: `5e39d73` (PATTERN_ADOPTION.md, +18 lines, intent-only docs), and upstream carries an evolved rewrite of the same declaration (`8aa3aa9`). Retirement after owner review loses nothing. No code delta exists to port.

## Identity

| Field | Value |
|---|---|
| Fork base (merge-base with upstream main) | `45da62d494506e4c9fe9630608a9b9920289dbdd` (fresco-game M8.2) |
| Upstream remote | `origin` = https://github.com/WyattAu/fresco.git (default branch `main`, tip `5462838`) |
| Fork HEAD at archive time | `5e39d73` on branch `phase-3e-text-tree` |
| Upstream ahead of fork | 94 commits (fork is stale, not diverged) |
| GitHub fork repo | none — `fresco-phase3` has no repo of its own; `origin` points at WyattAu/fresco. The local dir `~/dev/src/github.com/WyattAu/fresco` is a linked worktree of this same repository (checked out at `phase-4a-strip-parity` = upstream tip). |

## Delta measurement

```
git diff 45da62d..HEAD --stat
 PATTERN_ADOPTION.md | 18 ++++++++++++++++++
 1 file changed, 18 insertions(+)
```

Total: 1 commit, 1 file, +18/−0.

## Commit-by-commit classification

| Commit | Subject | Type | Touched | Status |
|---|---|---|---|---|
| `5e39d73` | PATTERN_ADOPTION: declare pattern relationships (M2) | intent-only (docs) | PATTERN_ADOPTION.md +18 | **fork-only** |

`git cherry origin/main HEAD` → `+ 5e39d73` (no patch-id match in upstream). However, upstream commit `8aa3aa9` carries the identical subject and is a superset rewrite: same T13/T17/P83 declarations with updated line anchors and prose covering the broader engine (game/charts/3D crates the snapshot predates). The fork copy differs only in its snapshot-scoped framing.

## Branch inventory (all tips verified ancestors of origin/main)

| Branch | Tip | Fork-only commits |
|---|---|---|
| main | `c4fecb8` | 0 |
| phase-3-controls | `c67d2c8` | 0 |
| phase-3b-gallery | `d4fd493` | 0 |
| phase-3c-styling | `7fb7cd5` | 0 |
| phase-3d-scroll-tabs | `81e08f0` | 0 |
| phase-3e-text-tree | `5e39d73` | **1** |
| phase-3f-tree | `10da30f` | 0 |
| phase-3g-cvd | `087e373` | 0 |
| phase-3h-select | `b38fa4f` | 0 |
| phase-4a-strip-parity | `5462838` | 0 (equals upstream tip) |
| publish-names | `812a399` | 0 |

## Recommendation per fork-only commit

- `5e39d73` — **superseded / abandon.** Upstream `8aa3aa9` is the living version of the same declaration. Do not port; delete with the fork.

## Evidence bundle

`docs/fork-delta.bundle` = `git bundle create docs/fork-delta.bundle 45da62d..HEAD` (self-contained patch of the full fork-only delta). Verify with `git bundle verify docs/fork-delta.bundle`.

## Retirement checklist (follow-up, NOT executed here)

1. Owner (estate ops) reviews this archive.
2. Confirm upstream `main` @ ≥ `5462838` retained.
3. Remove the local clone `~/dev/src/github.com/WyattAu/fresco-phase3` and its sibling worktree `~/dev/src/github.com/WyattAu/fresco` (same repo object store).
4. Delete the stale remote branch `phase-3e-text-tree` on origin after this archive lands (optional; tip is upstream-contained once the docs commit is considered).

## Dirty-state note (2026-12-04)

This worktree was clean at archive time. The sibling worktree `~/dev/src/github.com/WyattAu/fresco` had a foreign uncommitted change (`crates/fresco-game/src/lib.rs`); left untouched, not staged, not archived.
