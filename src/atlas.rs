//! Zero-dependency single-pass `FMR1` u32-RLE decoder and lazy GPU texture manager
//! for the 4 baked 512x384 chibi workout Mega-Atlases (`Curl`, `Press`, `PushUp`, `Flex`).
//!
//! Total uncompressed GPU footprint across all 4 poses = `4 * 512 * 384 * 4 = 3.00 MiB`,
//! staying cleanly inside the `4.00 MiB` `MAX_REGISTERED_IMAGE_BYTES` sandbox ceiling so
//! all 4 poses stay permanently resident once decoded with 0-fuel instant pose switching.

use flash_pinyin_theme_sdk::HostApi;

#[allow(dead_code)]
mod meta {
    include!(concat!(env!("OUT_DIR"), "/atlas_meta.rs"));
}

pub use meta::{
    ANIM_ATLAS_H, ANIM_ATLAS_W, ANIM_FRAME_COUNT, ANIM_GRID_COLS, ANIM_TILE_SIZE, ATLAS_H,
    ATLAS_W, GROUND_V, MAIN_SIZE, PoseMeta,
};

const POSE_CURL_RLE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/pose_curl.rle"));
const POSE_PRESS_RLE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/pose_press.rle"));
const POSE_PUSHUP_RLE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/pose_pushup.rle"));
const POSE_FLEX_RLE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/pose_flex.rle"));

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkoutPose {
    Curl = 0,
    Press = 1,
    PushUp = 2,
    Flex = 3,
}

impl WorkoutPose {
    pub fn next_exercise(self) -> Self {
        match self {
            Self::Curl => Self::Press,
            Self::Press => Self::PushUp,
            Self::PushUp | Self::Flex => Self::Curl,
        }
    }

    pub fn shader_kind(self) -> f32 {
        match self {
            Self::Curl => 0.0,
            Self::Press => 1.0,
            Self::PushUp => 2.0,
            Self::Flex => 3.0,
        }
    }

    pub fn meta(self) -> PoseMeta {
        match self {
            Self::Curl => meta::META_CURL,
            Self::Press => meta::META_PRESS,
            Self::PushUp => meta::META_PUSHUP,
            Self::Flex => meta::META_FLEX,
        }
    }

    fn rle_and_salt(self) -> (&'static [u8], u64) {
        match self {
            Self::Curl => (POSE_CURL_RLE, 0x574f_524b_4355_524c),     // "WORKCURL"
            Self::Press => (POSE_PRESS_RLE, 0x574f_524b_5052_4553),   // "WORKPRES"
            Self::PushUp => (POSE_PUSHUP_RLE, 0x574f_524b_5055_5348), // "WORKPUSH"
            Self::Flex => (POSE_FLEX_RLE, 0x574f_524b_464c_4558),     // "WORKFLEX"
        }
    }
}

fn fingerprint_key(salt: u64, data: &[u8]) -> u64 {
    let mut h: u64 = salt;
    let n = data.len();
    h ^= (n as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let step = (n / 32).max(1);
    let mut i = 0usize;
    while i < n {
        h = h.rotate_left(7) ^ u64::from(data[i]);
        h = h.wrapping_mul(0x1000_0000_01b3);
        i += step;
    }
    h | 1
}

/// Decodes an `FMR1` u32-RLE stream directly into premultiplied RGBA bytes in a single pass.
/// Transparent `[0, 0, 0, 0]` runs skip writes in O(1), keeping decode well within frame fuel.
pub fn decode_rle(data: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if data.len() < 8 || &data[0..4] != b"FMR1" {
        return None;
    }
    let w = u16::from_le_bytes([data[4], data[5]]) as u32;
    let h = u16::from_le_bytes([data[6], data[7]]) as u32;
    let total_bytes = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    let mut out = vec![0u8; total_bytes];

    let mut src = 8usize;
    let mut dst = 0usize;
    let len = data.len();

    while dst < total_bytes && src < len {
        let tag = data[src];
        src += 1;
        let count = ((tag & 0x7f) as usize) + 1;
        let byte_count = count * 4;
        let end = (dst + byte_count).min(total_bytes);
        if (tag & 0x80) != 0 {
            if src + 4 > len {
                return None;
            }
            let p0 = data[src];
            let p1 = data[src + 1];
            let p2 = data[src + 2];
            let p3 = data[src + 3];
            src += 4;
            if (p0 | p1 | p2 | p3) != 0 {
                let mut cur = dst;
                while cur + 4 <= end {
                    out[cur] = p0;
                    out[cur + 1] = p1;
                    out[cur + 2] = p2;
                    out[cur + 3] = p3;
                    cur += 4;
                }
            }
        } else {
            if src + byte_count > len {
                return None;
            }
            let actual = end - dst;
            out[dst..end].copy_from_slice(&data[src..src + actual]);
            src += byte_count;
        }
        dst = end;
    }

    Some((w, h, out))
}

/// Lazily decodes and uploads only the currently active pose's 512x384 Mega-Atlas.
pub fn ensure_pose_texture(host: &HostApi, pose: WorkoutPose) -> u64 {
    let (rle, salt) = pose.rle_and_salt();
    let key = fingerprint_key(salt, rle);
    if host.has_image(key) {
        return key;
    }
    if let Some((w, h, rgba)) = decode_rle(rle) {
        let _ = host.register_image(key, w, h, &rgba);
    }
    key
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_four_baked_atlases_decode_cleanly_within_gpu_budget() {
        let mut total_gpu_bytes = 0usize;
        for pose in [
            WorkoutPose::Curl,
            WorkoutPose::Press,
            WorkoutPose::PushUp,
            WorkoutPose::Flex,
        ] {
            let (rle, _) = pose.rle_and_salt();
            let (w, h, rgba) = decode_rle(rle).expect("valid FMR1 RLE");
            if pose.meta().is_animated {
                assert_eq!(w, ANIM_ATLAS_W);
                assert_eq!(h, ANIM_ATLAS_H);
            } else {
                assert_eq!(w, ATLAS_W);
                assert_eq!(h, ATLAS_H);
            }
            assert_eq!(rgba.len(), (w * h * 4) as usize);
            total_gpu_bytes += rgba.len();
            // Verify non-empty foreground pixels in main slot
            let opaque = rgba.chunks_exact(4).filter(|px| px[3] > 200).count();
            assert!(opaque > 5_000, "{pose:?} has too few opaque pixels: {opaque}");
        }
        assert!(
            total_gpu_bytes <= 4 * 1024 * 1024,
            "GPU texture total {total_gpu_bytes} exceeds 4 MiB host cap"
        );
    }
}
