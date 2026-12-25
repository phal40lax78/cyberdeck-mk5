// The views' switch: Character view picked or put off, the look
// shown fades out over 75 ms and the other fades in over the next 75, over
// one window the size of both (App::fx_step). No tear, smear or burst: a
// click switches the view, and nothing but the fade marks it. The fade
// itself runs in the Scene (scene.rs, fx-t) on Slint's frame clock: each
// look's prims are tagged once (tagged) and Slint fades the tags.

use crate::art::P;
use crate::scene::Prim;

/// The cross-fade's length: the Scene's fx-t runs over the same 150ms.
pub const FADE_MS: u64 = 150;

/// A look's prims for the switch: moved by `off` units and tagged as the
/// old look (1) or the new (2), for the Scene to fade.
pub fn tagged(base: &[Prim], layer: i32, off: P) -> Vec<Prim> {
    let mut out = self::layer(base, 1.0, off);
    for p in &mut out {
        p.layer = layer;
    }
    out
}

/// A look's prims drawn in a frame: at `content` of their opacity, moved
/// by `off` units; none at 0.
pub fn layer(base: &[Prim], content: f64, off: P) -> Vec<Prim> {
    if content <= 0.0 {
        return Vec::new();
    }
    base.iter()
        .cloned()
        .map(|mut p| {
            p.x += off.0 as f32;
            p.y += off.1 as f32;
            // a cut prim's box moves with it, or the cut lands off its prim
            if p.boxed {
                p.bx += off.0 as f32;
                p.by += off.1 as f32;
            }
            p.opacity *= content as f32;
            p
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene;

    /// Tagged prims are the layer's, whole, moved, each with its tag.
    #[test]
    fn tagged_prims_are_moved_and_marked() {
        let base = vec![scene::rect(4.0, 6.0, 10.0, 8.0, 0.0, 0xFF11_2233, 0, 0.0)];
        let out = tagged(&base, 2, (3.0, -2.0));
        assert_eq!(out[0].layer, 2);
        assert_eq!(out[0].opacity, base[0].opacity);
        assert_eq!(out[0].x, base[0].x + 3.0);
        assert_eq!(base[0].layer, 0);
    }

    /// A layer moves its prims and scales their opacity; at 0 it draws
    /// nothing, and it adds nothing of its own.
    #[test]
    fn a_layer_is_its_look_moved_and_faded() {
        let base = vec![scene::rect(4.0, 6.0, 10.0, 8.0, 0.0, 0xFF11_2233, 0, 0.0)];
        let out = layer(&base, 0.5, (3.0, -2.0));
        assert_eq!(out.len(), 1);
        assert_eq!((out[0].x, out[0].y), (base[0].x + 3.0, base[0].y - 2.0));
        assert_eq!(out[0].opacity, base[0].opacity * 0.5);
        assert!(layer(&base, 0.0, (0.0, 0.0)).is_empty());
    }

    /// A cut prim's box moves with it: the cut keeps to the same part of it.
    #[test]
    fn a_layer_moves_a_cut_with_its_prim() {
        let mut base = vec![scene::rect(4.0, 6.0, 10.0, 8.0, 0.0, 0xFF11_2233, 0, 0.0)];
        scene::cut(&mut base, (4.0, 6.0, 10.0, 4.0));
        let out = layer(&base, 1.0, (3.0, -2.0));
        assert_eq!(
            (out[0].bx, out[0].by, out[0].bw, out[0].bh),
            (base[0].bx + 3.0, base[0].by - 2.0, base[0].bw, base[0].bh)
        );
    }
}
