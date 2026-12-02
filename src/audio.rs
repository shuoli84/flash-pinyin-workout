//! Zero-dependency synthesized playful gym SFX (iron clink, pose-switch swoosh,
//! commit pump chord, flex sparkle fanfare, backspace breath).

use flash_pinyin_theme_sdk::HostApi;

pub const SOUND_KEY_IRON: u64 = 0x574b_5301;
pub const SOUND_SWITCH_POP: u64 = 0x574b_5302;
pub const SOUND_FLEX_SHINE: u64 = 0x574b_5303;
pub const SOUND_BACKSPACE_HUFF: u64 = 0x574b_5304;

pub fn ensure_sound(host: &HostApi, key: u64) {
    if host.has_sound(key) {
        return;
    }
    const SR: u32 = 16_000;
    let sr_f = SR as f32;
    match key {
        SOUND_KEY_IRON => {
            // Crisp playful mini-dumbbell metallic tap (30 ms)
            let n = 480usize;
            let mut out = Vec::with_capacity(n);
            let (mut s1, mut c1) = (0.0_f32, 1.0_f32);
            let (ds1, dc1) = (2.0 * core::f32::consts::PI * 980.0 / sr_f).sin_cos();
            let (mut s2, mut c2) = (0.0_f32, 1.0_f32);
            let (ds2, dc2) = (2.0 * core::f32::consts::PI * 2460.0 / sr_f).sin_cos();
            let mut env = 1.0_f32;
            for i in 0..n {
                let atk = (i as f32 / 10.0).min(1.0);
                out.push(((s1 * 0.36 + s2 * 0.24) * env * atk).clamp(-0.9, 0.9));
                let ns1 = s1 * dc1 + c1 * ds1;
                c1 = c1 * dc1 - s1 * ds1;
                s1 = ns1;
                let ns2 = s2 * dc2 + c2 * ds2;
                c2 = c2 * dc2 - s2 * ds2;
                s2 = ns2;
                env *= 0.984;
            }
            host.register_sound_pcm_f32(key, SR, 1, &out);
        }
        SOUND_SWITCH_POP => {
            // Bouncy upward cartoon pop when switching workout exercise (90 ms)
            let n = 1440usize;
            let mut out = Vec::with_capacity(n);
            let mut phase = 0.0_f32;
            let mut env = 1.0_f32;
            for i in 0..n {
                let u = i as f32 / n as f32;
                let freq = 340.0 + 480.0 * u * u;
                phase += 2.0 * core::f32::consts::PI * freq / sr_f;
                let atk = (i as f32 / 20.0).min(1.0);
                out.push((phase.sin() * 0.42 * env * atk).clamp(-0.9, 0.9));
                env *= 0.9972;
            }
            host.register_sound_pcm_f32(key, SR, 1, &out);
        }
        SOUND_FLEX_SHINE => {
            // Heroic anime sparkle triad for Bodybuilding Flex Show-Off (C5 -> E5 -> G5 -> C6, 220 ms)
            let n = 3520usize;
            let mut out = Vec::with_capacity(n);
            let freqs = [523.25_f32, 659.25, 783.99, 1046.5];
            let starts = [0usize, 480, 960, 1440];
            let mut s = [0.0_f32; 4];
            let mut c = [1.0_f32; 4];
            let mut e = [1.0_f32; 4];
            let mut ds = [0.0_f32; 4];
            let mut dc = [1.0_f32; 4];
            for k in 0..4 {
                let (sk, ck) = (2.0 * core::f32::consts::PI * freqs[k] / sr_f).sin_cos();
                ds[k] = sk;
                dc[k] = ck;
            }
            for i in 0..n {
                let mut v = 0.0_f32;
                for k in 0..4 {
                    if i >= starts[k] {
                        let atk = ((i - starts[k]) as f32 / 24.0).min(1.0);
                        v += s[k] * e[k] * atk * (0.22 + k as f32 * 0.04);
                        e[k] *= 0.9984;
                        let ns = s[k] * dc[k] + c[k] * ds[k];
                        c[k] = c[k] * dc[k] - s[k] * ds[k];
                        s[k] = ns;
                    }
                }
                out.push(v.clamp(-0.9, 0.9));
            }
            host.register_sound_pcm_f32(key, SR, 1, &out);
        }
        SOUND_BACKSPACE_HUFF => {
            // Soft downward boop when correcting a typo (85 ms)
            let n = 1360usize;
            let mut out = Vec::with_capacity(n);
            let mut phase = 0.0_f32;
            let mut env = 1.0_f32;
            for i in 0..n {
                let u = i as f32 / n as f32;
                let freq = 480.0 - 210.0 * u;
                phase += 2.0 * core::f32::consts::PI * freq / sr_f;
                let atk = (i as f32 / 20.0).min(1.0);
                out.push((phase.sin() * 0.34 * env * atk).clamp(-0.9, 0.9));
                env *= 0.9968;
            }
            host.register_sound_pcm_f32(key, SR, 1, &out);
        }
        _ => {}
    }
}
