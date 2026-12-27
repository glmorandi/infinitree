# Procedural tree: testing

**Updated:** 2026-12-27 · [Design](design.md) · [Implementation](implementation.md)

## Acceptance criteria
- [x] The same seed and growth give the same wood geometry and leaf count. *(`src/tree.rs` › same_seed_and_growth_give_the_same_tree)*
- [x] A new sprout has two leaves and no branches. *(`src/tree.rs` › a_sprout_has_two_leaves_and_no_branches)*
- [x] Branch count never drops and leaves stay within budget at every step. *(`src/tree.rs` › growing_only_adds_branches_and_stays_in_budget)*
- [ ] Existing branches never move as the tree grows. *(not proven: no test compares positions)*
- [ ] 60 fps desktop, 30 fps phone. *(not proven: measured only on an Apple M4, see [Architecture](../../ARCHITECTURE.md#performance))*

## Playtest checks
1. Run `./build-web.sh dev`, open with `?grow=2000000`: a full crown on a rooted trunk.
2. Open with `?grow=180000000`: glowing cosmic foliage on a sky island among planets.
