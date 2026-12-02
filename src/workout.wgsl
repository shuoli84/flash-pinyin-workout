// Flash Pinyin Workout — 2.5D Chibi Workout Deformation Fragment Shader (WGSL)
//
// Samples the active 512x384 Mega-Atlas bound via `flash_pinyin_tex`:
//   - Main chibi character (384x384): atlas UV [0.00..0.75, 0.00..1.00]
//   - Weight mask          (128x128): atlas UV [0.75..1.00, 0.00..0.3333]
//       R = active workout arms/dumbbells (or upper-body push-up lever)
//       G = chest / core breathing & pump swell
//       B = head & spiky hair nod / sway
//       A = headband / sparkle / shoulder specular glow
//   - Blink patch          (128x128): atlas UV [0.75..1.00, 0.3333..0.6667]
//   - Happy/hype patch     (128x128): atlas UV [0.75..1.00, 0.6667..1.0000]
//
// Uniforms (0..15):
//   0: rep_wave      (-1..1)   continuous workout rep cycle
//   1: pump_impulse  (-1..1.5) 2nd-order spring impulse from typing
//   2: head_tilt     (rad)     playful head nod/tilt
//   3: pop_squash    (-0.3..1) elastic squash-and-stretch on pose switch / click
//   4: blink_w       (0..1)    natural blink blend weight
//   5: happy_w       (0..1)    pumped happy `^ ^` eyes blend weight
//   6: pose_kind     (0..3)    0=Curl, 1=Press, 2=PushUp, 3=Flex
//   7: glow_energy   (0..1.5)  typing energy & pump glow
//   8: breath        (-1..1)   subtle rhythmic breathing
//   9: flex_w        (0..1)    show-off flex golden sheen & aura weight
//  10: motion_scale  (0..1.8)  user-configurable motion intensity
//  11: rim_strength  (0..1)    adaptive dark/light rim light strength
//  12: face_u0       (0..1)    face patch rect u0 in main UV
//  13: face_v0       (0..1)    face patch rect v0 in main UV
//  14: face_uw       (0..1)    face patch rect width in main UV
//  15: face_vh       (0..1)    face patch rect height in main UV

fn sample_main_atlas(p: vec2<f32>) -> vec4<f32> {
    if (p.x < 0.003 || p.x > 0.997 || p.y < 0.003 || p.y > 0.997) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let c = clamp(p, vec2<f32>(0.003, 0.003), vec2<f32>(0.997, 0.997));
    return flash_pinyin_sample_image(vec2<f32>(c.x * 0.75, c.y));
}

fn sample_mask_atlas(p: vec2<f32>) -> vec4<f32> {
    let cp = clamp(p, vec2<f32>(0.005, 0.005), vec2<f32>(0.995, 0.995));
    let uv = vec2<f32>(0.75 + cp.x * 0.25, cp.y * 0.33333334);
    return flash_pinyin_sample_image(uv);
}

fn sample_expr_patch(local_uv: vec2<f32>, slot: f32) -> vec4<f32> {
    let c = clamp(local_uv, vec2<f32>(0.015, 0.015), vec2<f32>(0.985, 0.985));
    let v_base = (1.0 + slot) * 0.33333334;
    let uv = vec2<f32>(0.75 + c.x * 0.25, v_base + c.y * 0.33333334);
    return flash_pinyin_sample_image(uv);
}

// Samples one of the 9 animation frames (0..8) from any 512x512 3x3 animated sprite sheet
// (each tile is 170x170 pixels with ground contact points pixel-locked to GROUND_V).
fn sample_anim_frame(p: vec2<f32>, frame_idx: f32) -> vec4<f32> {
    if (p.x < 0.008 || p.x > 0.992 || p.y < 0.008 || p.y > 0.992) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let f = clamp(floor(frame_idx + 0.5), 0.0, 8.0);
    let row = floor(f / 3.0);
    let col = f - row * 3.0;
    let tile_uv = 170.0 / 512.0;
    let c = clamp(p, vec2<f32>(0.012, 0.012), vec2<f32>(0.988, 0.988));
    let uv = vec2<f32>((col + c.x) * tile_uv, (row + c.y) * tile_uv);
    return flash_pinyin_sample_image(uv);
}

fn warp_workout_uv(uv: vec2<f32>, t: f32) -> vec3<f32> {
    let motion = flash_pinyin_param(10u);
    let rep_wave = flash_pinyin_param(0u) * motion;
    let pump = flash_pinyin_param(1u) * motion;
    let head_tilt = flash_pinyin_param(2u) * motion;
    let pop_squash = flash_pinyin_param(3u) * motion;
    let pose_kind = flash_pinyin_param(6u);
    let breath = flash_pinyin_param(8u) * motion;

    // Anchor bottom ground line (GROUND_V ~ 0.979) firmly to the candidate card top border
    let ground_v = 0.979;
    var p = uv;
    let above_ground = ground_v - p.y;

    // 1. Elastic squash-and-stretch on pose switch / keystroke bounce anchored at feet/hands
    let sq_y = 1.0 - pop_squash * 0.095 + pump * 0.014;
    let sq_x = 1.0 + pop_squash * 0.068 - pump * 0.008;
    p.x = 0.5 + (p.x - 0.5) * sq_x;
    p.y = ground_v - above_ground * sq_y;

    // Sample smooth 4-channel weight mask
    let mask = sample_mask_atlas(p);
    let w_arm = mask.r;
    let w_chest = mask.g;
    let w_head = mask.b;
    let w_glow = mask.a;

    // Ground pin factor: keeps sneaker soles & palms strictly planted on top of candidate bar
    let foot_free = smoothstep(0.96, 0.78, p.y);

    // 2. Pose-specific continuous workout kinematics
    if (pose_kind < 0.5) {
        // POSE 0: Alternating Dumbbell Curl
        let side_sign = smoothstep(0.41, 0.59, p.x) * 2.0 - 1.0;
        let curl_phase = rep_wave * side_sign + pump * 0.28;
        let arm_lift = curl_phase * 0.052 * w_arm;
        p.y = p.y + arm_lift;
        p.x = p.x + side_sign * arm_lift * 0.22;
        // Subtle rhythmic knee-bend bounce synced to rep peak
        let bounce = (abs(rep_wave) * 0.013 + max(pump, 0.0) * 0.015) * foot_free;
        p.y = p.y + bounce;
    } else if (pose_kind < 1.5) {
        // POSE 1: Overhead Dumbbell Press
        let lift_u = (rep_wave * 0.5 + 0.5);
        let press_lift = (lift_u * 0.068 + max(pump, 0.0) * 0.022) * w_arm;
        p.y = p.y + press_lift;
        // Slight inward arc as dumbbells rise overhead
        p.x = 0.5 + (p.x - 0.5) * (1.0 + press_lift * 0.55);
        let drive_bounce = ((lift_u - 0.5) * 0.018 + max(pump, 0.0) * 0.016) * foot_free;
        p.y = p.y + drive_bounce;
    } else if (pose_kind < 2.5) {
        // POSE 2: Push-Up directly on top of the candidate bar!
        // w_arm smoothly ramps from 0 at toes & palms up to 1 on shoulders/chest/head
        let dip_u = (rep_wave * 0.5 + 0.5);
        let dip_amt = (dip_u * 0.078 + max(pump, 0.0) * 0.018) * w_arm;
        // Subtracting from p.y shifts sampled image DOWNWARD (dipping body toward bar!)
        p.y = p.y - dip_amt;
        // Tiny forward shift as chest lowers into push-up
        p.x = p.x - dip_amt * 0.16;
    } else {
        // POSE 3: Double Biceps Flex Show-Off!
        let flex_pulse = (0.5 + 0.5 * sin(t * 7.2)) * motion + max(pump, 0.0) * 0.45;
        let swell = 1.0 + (0.044 * flex_pulse) * (w_arm + w_chest * 0.72);
        p.x = 0.5 + (p.x - 0.5) / swell;
        p.y = p.y + (0.018 * flex_pulse * w_arm);
        // Energetic proud micro-flex vibration on peak arms
        let tremor = sin(t * 24.0) * 0.0032 * w_arm * motion;
        p.x = p.x + tremor;
    }

    // 3. Organic chest & core breathing / pump expansion
    let chest_expand = (breath * 0.012 + max(pump, 0.0) * 0.014) * w_chest;
    p.x = 0.5 + (p.x - 0.5) / (1.0 + chest_expand);
    p.y = p.y + breath * 0.007 * (w_chest + w_head * 0.5);

    // 4. Playful head tilt / nod around neck pivot
    let pivot = select(vec2<f32>(0.50, 0.50), vec2<f32>(0.64, 0.64), pose_kind > 1.5 && pose_kind < 2.5);
    let angle = head_tilt * w_head;
    let ca = cos(angle);
    let sa = sin(angle);
    let rel = p - pivot;
    p = pivot + vec2<f32>(rel.x * ca - rel.y * sa, rel.x * sa + rel.y * ca);

    return vec3<f32>(p.x, p.y, w_glow);
}

fn flash_pinyin_fragment(in: FlashPinyinInput) -> vec4<f32> {
    let t = flash_pinyin.time;
    let glow_energy = flash_pinyin_param(7u);
    let flex_w = clamp(flash_pinyin_param(9u), 0.0, 1.0);
    let motion = flash_pinyin_param(10u);
    let rim_strength = flash_pinyin_param(11u);
    let is_dark = flash_pinyin.is_dark;
    let f_u0_flag = flash_pinyin_param(12u);

    // Generalized 9-frame (16-step ping-pong) 512x512 3x3 animated sprite-sheet path
    // Triggered for any pose baked from `art/<pose>_anim.gif` (signaled by uniform 12 < 0.0).
    if (f_u0_flag < 0.0) {
        let frame_idx = flash_pinyin_param(0u);
        let pop_squash = flash_pinyin_param(3u) * motion;
        let ground_v = 0.979;
        var p = in.uv;
        let above_ground = ground_v - p.y;
        let sq_y = 1.0 - pop_squash * 0.085;
        let sq_x = 1.0 + pop_squash * 0.055;
        p.x = 0.5 + (p.x - 0.5) * sq_x;
        p.y = ground_v - above_ground * sq_y;

        let col = sample_anim_frame(p, frame_idx);
        if (col.a <= 0.003) {
            let aura_power = max(flex_w * 0.95, max(glow_energy - 0.35, 0.0) * 0.55);
            if (aura_power > 0.06) {
                let off = 0.022;
                let a_n = sample_anim_frame(p + vec2<f32>(off, 0.0), frame_idx).a
                        + sample_anim_frame(p - vec2<f32>(off, 0.0), frame_idx).a
                        + sample_anim_frame(p + vec2<f32>(0.0, off), frame_idx).a
                        + sample_anim_frame(p - vec2<f32>(0.0, off), frame_idx).a;
                let pulse = 0.78 + 0.22 * sin(t * 6.5);
                let aura = clamp(a_n * 0.25, 0.0, 1.0) * aura_power * 0.36 * pulse;
                if (aura > 0.003) {
                    let gold = vec3<f32>(1.0, 0.84, 0.24);
                    let aura_rgb = mix(flash_pinyin.accent.rgb, gold, flex_w * 0.78);
                    return vec4<f32>(aura_rgb * aura, aura);
                }
            }
            return vec4<f32>(0.0, 0.0, 0.0, 0.0);
        }

        let safe_a = max(col.a, 0.001);
        var rgb = clamp(col.rgb / safe_a, vec3<f32>(0.0), vec3<f32>(1.0));
        if (flex_w > 0.05) {
            let sweep_pos = fract(t * 0.95) * 2.2 - 0.6;
            let band = smoothstep(0.16, 0.0, abs((p.x + p.y * 0.55) - sweep_pos));
            rgb = min(rgb + vec3<f32>(1.0, 0.95, 0.72) * band * flex_w * 0.28, vec3<f32>(1.0));
        }
        if (rim_strength > 0.01 && col.a > 0.30) {
            let eps = 0.014;
            let a_l = sample_anim_frame(p - vec2<f32>(eps, 0.0), frame_idx).a;
            let a_r = sample_anim_frame(p + vec2<f32>(eps, 0.0), frame_idx).a;
            let a_u = sample_anim_frame(p - vec2<f32>(0.0, eps), frame_idx).a;
            let edge = clamp(1.0 - min(min(a_l, a_r), a_u), 0.0, 1.0);
            let rim = edge * rim_strength * (0.14 + is_dark * 0.24 + flex_w * 0.42 + glow_energy * 0.14);
            let rim_col = mix(flash_pinyin.accent.rgb, vec3<f32>(1.0, 0.90, 0.42), 0.45 + flex_w * 0.4);
            rgb = min(rgb + rim_col * rim, vec3<f32>(1.0));
        }
        return vec4<f32>(rgb * col.a, col.a);
    }

    let warped = warp_workout_uv(in.uv, t);
    let p = warped.xy;
    let w_glow = warped.z;

    var col = sample_main_atlas(p);
    if (col.a <= 0.003) {
        // Golden/fiery silhouette aura behind character when flexing or on high typing combo
        let aura_power = max(flex_w * 0.95, max(glow_energy - 0.35, 0.0) * 0.55);
        if (aura_power > 0.06) {
            let off = 0.022;
            let a_n = sample_main_atlas(p + vec2<f32>(off, 0.0)).a
                    + sample_main_atlas(p - vec2<f32>(off, 0.0)).a
                    + sample_main_atlas(p + vec2<f32>(0.0, off)).a
                    + sample_main_atlas(p - vec2<f32>(0.0, off)).a;
            let pulse = 0.78 + 0.22 * sin(t * 6.5);
            let aura = clamp(a_n * 0.25, 0.0, 1.0) * aura_power * 0.38 * pulse;
            if (aura > 0.003) {
                let gold = vec3<f32>(1.0, 0.84, 0.24);
                let aura_rgb = mix(flash_pinyin.accent.rgb, gold, flex_w * 0.78);
                return vec4<f32>(aura_rgb * aura, aura);
            }
        }
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }

    // 5. Seamless face expression patch compositing in the SAME warped coordinate space
    let f_u0 = flash_pinyin_param(12u);
    let f_v0 = flash_pinyin_param(13u);
    let f_uw = max(flash_pinyin_param(14u), 0.05);
    let f_vh = max(flash_pinyin_param(15u), 0.05);
    let f_uv = (p - vec2<f32>(f_u0, f_v0)) / vec2<f32>(f_uw, f_vh);

    let blink_w = clamp(flash_pinyin_param(4u), 0.0, 1.0);
    let happy_w = clamp(flash_pinyin_param(5u), 0.0, 1.0);

    if (f_uv.x > 0.0 && f_uv.x < 1.0 && f_uv.y > 0.0 && f_uv.y < 1.0) {
        let edge_x = smoothstep(0.0, 0.12, f_uv.x) * smoothstep(0.0, 0.12, 1.0 - f_uv.x);
        let edge_y = smoothstep(0.0, 0.12, f_uv.y) * smoothstep(0.0, 0.12, 1.0 - f_uv.y);
        let patch_mask = edge_x * edge_y;
        if (patch_mask > 0.001) {
            if (happy_w > 0.005) {
                let expr = sample_expr_patch(f_uv, 1.0);
                col = mix(col, expr, happy_w * patch_mask);
            } else if (blink_w > 0.005) {
                let expr = sample_expr_patch(f_uv, 0.0);
                col = mix(col, expr, blink_w * patch_mask);
            }
        }
    }

    // Un-premultiply for crisp cel-shaded sheen & rim light
    let safe_a = max(col.a, 0.001);
    var rgb = clamp(col.rgb / safe_a, vec3<f32>(0.0), vec3<f32>(1.0));

    // 6. Headband / sparkle / shoulder highlight pulse + diagonal flex shimmer sweep
    let shimmer_pulse = 0.65 + 0.35 * sin(t * 5.0);
    let glow_boost = w_glow * (0.05 + glow_energy * 0.16 + flex_w * 0.24) * shimmer_pulse;
    let gold_hi = vec3<f32>(1.0, 0.92, 0.56);
    rgb = min(rgb + mix(flash_pinyin.accent.rgb, gold_hi, 0.6) * glow_boost, vec3<f32>(1.0));

    if (flex_w > 0.05) {
        // Sweeping anime specular gleam across shoulders & biceps while showing off
        let sweep_pos = fract(t * 0.95) * 2.2 - 0.6;
        let band = smoothstep(0.16, 0.0, abs((p.x + p.y * 0.55) - sweep_pos));
        rgb = min(rgb + vec3<f32>(1.0, 0.95, 0.72) * band * flex_w * 0.28, vec3<f32>(1.0));
    }

    // 7. Adaptive Dark/Light desktop rim integration
    if (rim_strength > 0.01 && col.a > 0.30) {
        let eps = 0.012;
        let a_l = sample_main_atlas(p - vec2<f32>(eps, 0.0)).a;
        let a_r = sample_main_atlas(p + vec2<f32>(eps, 0.0)).a;
        let a_u = sample_main_atlas(p - vec2<f32>(0.0, eps)).a;
        let edge = clamp(1.0 - min(min(a_l, a_r), a_u), 0.0, 1.0);
        let rim = edge * rim_strength * (0.16 + is_dark * 0.28 + flex_w * 0.42 + glow_energy * 0.14);
        let rim_col = mix(flash_pinyin.accent.rgb, vec3<f32>(1.0, 0.90, 0.42), 0.45 + flex_w * 0.4);
        rgb = min(rgb + rim_col * rim, vec3<f32>(1.0));
    }

    return vec4<f32>(rgb * col.a, col.a);
}
