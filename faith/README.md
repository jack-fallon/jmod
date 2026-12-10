# Faith Runner movement (vendored)

`faith_move/` is the movement crate of [tnrjns/faith-runner](https://github.com/tnrjns/faith-runner)
(Mirror's Edge style parkour in Rust), originally copied from the `main` branch zip downloaded
2026-10-07 (`faith-runner-main.zip`, sha256 `3c46d92ff3737ac9…`). It depends only on `glam`.

Upstream added the [MIT license](https://github.com/tnrjns/faith-runner/commit/2e8b92d8520ee56440d235e9c7100771e4fdbf51)
on 2026-10-15. See [LICENSE](LICENSE) for the copyright and license text.
JMOD modifies the greybox and Rooftops course code.

IW4L drives it from `crates/graphics/render_anim/src/faith.rs` (the `faith` command, Sandbox spawn menu and
N menu): IW4's player collision answers its `World` sweeps, and the camera and player position come
back from it. Only the movement crate is used: the Mirror's Edge body, animations and sounds
(`faith_anim`, `me_assets`) need a Mirror's Edge install and are not included.

Update by copying `crates/faith_move` from a newer checkout over `faith_move/`.
