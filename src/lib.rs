//! `flash-pinyin-workout` — Compact Top-Perched Chibi Cartoon Muscle Mascot Theme for Flash Pinyin.
//!
//! Inspired by `flash-mascot` (`top` pose), featuring a cute simplified cartoon-anime chibi
//! bodybuilder standing & exercising right on top of the candidate card:
//! - Always working out continuously at 60 FPS via a single-pass WGSL 2.5D deformation shader
//!   (`workout.wgsl`) sampling 4 baked 512x384 `FMR1` Mega-Atlases (`Curl`, `Press`, `PushUp`, `Flex`)
//! - Automatically accelerates and cycles workout exercises as you type (`Curl -> Press -> PushUp`)
//! - Strikes a sparkling golden Bodybuilding Double-Biceps Flex Show-Off pose on commits, combos,
//!   or non-capturing clicks, with persistent workout counters saved in `save.bin`
//! - Full support for Horizontal compact, Vertical list, and 3-column Expanded layouts in both
//!   macOS Light & Dark modes.

mod atlas;
mod audio;
mod rig;

use core::cell::RefCell;
use flash_pinyin_theme_sdk::{
    AlignH, AlignV, BackdropSpec, CandidateDirectionAbi, CandidateSortAbi, Canvas, HitRegion,
    HitTarget, HostApi, LayoutRequest, PathCmd, PluginLayoutResult, PointF, PreeditSpanStyle,
    PreeditTheme, RectF, RenderRequest, Rgba, SpriteInstance, ThemeEvent, ThemeEventKind,
    ThemeMetadata, ThemeParamKind, ThemeParamSpec, ThemePlugin, UnderlineKind,
    abi::{Decoder, Encoder},
    capabilities, export_theme, shader_flags, text_flags,
};
use rig::{HIT_FLEX_NOW, HIT_NEXT_POSE, HIT_STATS_BADGE, WorkoutRig};

include!(concat!(env!("OUT_DIR"), "/theme_config.rs"));

const WORKOUT_SHADER_KEY: u64 = 0x574f_524b_5348_4452; // "WORKSHDR"
const WORKOUT_WGSL: &str = include_str!("workout.wgsl");

#[derive(Default)]
pub struct FlashWorkoutTheme {
    rig: RefCell<WorkoutRig>,
}

struct LaidOutItem {
    rect: RectF,
    index: u32,
    text: String,
    is_emoji: bool,
    number: Option<String>,
    number_width: f32,
}

struct LaidOutControl {
    rect: RectF,
    text: String,
    enabled: bool,
}

struct WorkoutLayoutBlob {
    width: f32,
    height: f32,
    card_rect: RectF,
    mascot_rect: RectF,
    mascot_align: u8, // 0 = right, 1 = center, 2 = left
    body_hit_idx: u32,
    head_hit_idx: u32,
    badge_rect: RectF,
    compact: bool,
    font_size: f32,
    items: Vec<LaidOutItem>,
    controls: Vec<LaidOutControl>,
}

impl WorkoutLayoutBlob {
    fn encode(&self) -> Vec<u8> {
        let mut e = Encoder::with_capacity(384);
        e.push_f32(self.width);
        e.push_f32(self.height);
        e.push_rect(self.card_rect);
        e.push_rect(self.mascot_rect);
        e.push_u8(self.mascot_align);
        e.push_u32(self.body_hit_idx);
        e.push_u32(self.head_hit_idx);
        e.push_rect(self.badge_rect);
        e.push_bool(self.compact);
        e.push_f32(self.font_size);
        e.push_u32(self.items.len() as u32);
        for item in &self.items {
            e.push_rect(item.rect);
            e.push_u32(item.index);
            e.push_str(&item.text);
            e.push_bool(item.is_emoji);
            e.push_opt_str(item.number.as_deref());
            e.push_f32(item.number_width);
        }
        e.push_u32(self.controls.len() as u32);
        for ctrl in &self.controls {
            e.push_rect(ctrl.rect);
            e.push_str(&ctrl.text);
            e.push_bool(ctrl.enabled);
        }
        e.into_bytes()
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        let mut d = Decoder::new(bytes);
        let width = d.read_f32("w").ok()?;
        let height = d.read_f32("h").ok()?;
        let card_rect = d.read_rect("card").ok()?;
        let mascot_rect = d.read_rect("mascot").ok()?;
        let mascot_align = d.read_u8().ok()?;
        let body_hit_idx = d.read_u32().ok()?;
        let head_hit_idx = d.read_u32().ok()?;
        let badge_rect = d.read_rect("badge").ok()?;
        let compact = d.read_bool().ok()?;
        let font_size = d.read_f32("fs").ok()?;
        let item_count = d.read_u32().ok()? as usize;
        let mut items = Vec::with_capacity(item_count);
        for _ in 0..item_count {
            items.push(LaidOutItem {
                rect: d.read_rect("item.rect").ok()?,
                index: d.read_u32().ok()?,
                text: d.read_str(4096, "item.text").ok()?,
                is_emoji: d.read_bool().ok()?,
                number: d.read_opt_str(32, "item.num").ok()?,
                number_width: d.read_f32("item.nw").ok()?,
            });
        }
        let ctrl_count = d.read_u32().ok()? as usize;
        let mut controls = Vec::with_capacity(ctrl_count);
        for _ in 0..ctrl_count {
            controls.push(LaidOutControl {
                rect: d.read_rect("ctrl.rect").ok()?,
                text: d.read_str(128, "ctrl.text").ok()?,
                enabled: d.read_bool().ok()?,
            });
        }
        Some(Self {
            width,
            height,
            card_rect,
            mascot_rect,
            mascot_align,
            body_hit_idx,
            head_hit_idx,
            badge_rect,
            compact,
            font_size,
            items,
            controls,
        })
    }
}

const SHADOW_PAD: f32 = 10.0;
const TOP_CLEARANCE: f32 = 4.0;
const CARD_PAD_X: f32 = 12.0;
const CARD_PAD_Y: f32 = 9.0;
const CELL_PAD_L: f32 = 10.0;
const CELL_PAD_R: f32 = 11.0;
const CELL_PAD_Y: f32 = 5.0;
const ITEM_GAP: f32 = 6.0;
const NUM_GAP: f32 = 5.0;
const COMPACT_NAV_W: f32 = 42.0;
const FOOTER_H: f32 = 28.0;
const FIXED_COMPACT_CARD_W: f32 = 520.0;
const FIXED_VERTICAL_CARD_W: f32 = 340.0;
const FIXED_EXPANDED_CARD_W: f32 = 490.0;

fn effective_font(font_size: u8) -> f32 {
    (f32::from(font_size) + 1.0).clamp(13.0, 28.0)
}

fn number_font(font: f32) -> f32 {
    (font * 0.68).clamp(10.0, 16.0)
}

/// Compact chibi stage box on top of the candidate bar (~92pt box -> ~67pt visible standing chibi,
/// with clean transparent headroom above his hair so overhead dumbbell press never shrinks his body).
fn chibi_box_size(host: &HostApi) -> f32 {
    let scale = host.param_f32("mascot_scale", 1.0).clamp(0.65, 1.45);
    (92.0 * scale).round().clamp(60.0, 134.0)
}

fn mascot_align_idx(host: &HostApi) -> u8 {
    host.param_enum_index("mascot_align", 0).min(2) as u8
}

fn fixed_card_width(req: &LayoutRequest, font: f32) -> f32 {
    let compact = req.direction == CandidateDirectionAbi::Horizontal && !req.expanded;
    let font_scale = (font / 17.0).max(1.0);
    let max_card_w = (req.max_width - SHADOW_PAD * 2.0).max(250.0);
    let base = if compact {
        FIXED_COMPACT_CARD_W
    } else if req.expanded {
        FIXED_EXPANDED_CARD_W
    } else {
        FIXED_VERTICAL_CARD_W
    };
    (base * font_scale).min(max_card_w)
}

fn resolved_accent(host: &HostApi, req_accent: Rgba) -> Rgba {
    match host.param_enum_index("accent_style", 0) {
        1 => req_accent,
        2 => Rgba::rgb(239, 68, 68),  // Crimson gym red
        3 => Rgba::rgb(56, 189, 248), // Electric cyan
        _ => Rgba::rgb(249, 115, 22), // Fiery ember orange
    }
}

fn mix_rgba(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let u = t.clamp(0.0, 1.0);
    let inv = 1.0 - u;
    Rgba::new(
        (f32::from(a.r) * inv + f32::from(b.r) * u).round() as u8,
        (f32::from(a.g) * inv + f32::from(b.g) * u).round() as u8,
        (f32::from(a.b) * inv + f32::from(b.b) * u).round() as u8,
        (f32::from(a.a) * inv + f32::from(b.a) * u).round() as u8,
    )
}

/// Draws a crisp 4-point cartoon anime sparkle star (`✦`).
fn draw_four_point_star(canvas: &mut Canvas, cx: f32, cy: f32, r: f32, col: Rgba) {
    if r < 1.2 || col.a < 10 {
        return;
    }
    let inner = r * 0.30;
    let cmds = vec![
        PathCmd::MoveTo(PointF::new(cx, cy - r)),
        PathCmd::LineTo(PointF::new(cx + inner, cy - inner)),
        PathCmd::LineTo(PointF::new(cx + r, cy)),
        PathCmd::LineTo(PointF::new(cx + inner, cy + inner)),
        PathCmd::LineTo(PointF::new(cx, cy + r)),
        PathCmd::LineTo(PointF::new(cx - inner, cy + inner)),
        PathCmd::LineTo(PointF::new(cx - r, cy)),
        PathCmd::LineTo(PointF::new(cx - inner, cy - inner)),
        PathCmd::Close,
    ];
    canvas.fill_path(cmds, col);
}

fn draw_workout_particles(
    canvas: &mut Canvas,
    mascot: RectF,
    particle_clock: f32,
    accent: Rgba,
    is_dark: bool,
    energy: f32,
    flex_w: f32,
    is_sweating: bool,
) {
    // 1. Twinkling 4-point golden anime sparkles around the chibi when flexing or hyped!
    let star_intensity = flex_w.max(((energy - 0.55) * 0.8).clamp(0.0, 0.7));
    if star_intensity > 0.08 {
        let offsets: [(f32, f32, f32, f32); 6] = [
            (0.08, 0.24, 5.2, 0.0),
            (0.92, 0.20, 5.8, 1.3),
            (0.04, 0.62, 4.4, 2.5),
            (0.96, 0.58, 4.6, 3.8),
            (0.22, 0.08, 3.8, 4.9),
            (0.80, 0.10, 4.2, 5.7),
        ];
        for (ox, oy, base_r, phase_off) in offsets {
            let tw = 0.45 + 0.55 * (particle_clock * 4.8 + phase_off).sin();
            let r = base_r * (0.65 + tw * 0.50) * (0.55 + star_intensity * 0.45);
            let alpha = (star_intensity * (150.0 + tw * 105.0)).clamp(0.0, 250.0) as u8;
            let px = mascot.x + mascot.width * ox;
            let py = mascot.y + mascot.height * oy - tw * 2.5;
            let gold = Rgba::new(250, 204, 21, alpha);
            draw_four_point_star(canvas, px, py, r, gold);
            if r > 3.2 {
                let core = Rgba::new(255, 252, 232, alpha);
                draw_four_point_star(canvas, px, py, r * 0.48, core);
            }
        }
    }

    // 2. Cute rising mini sparks & occasional cartoon sweat drops while pumping
    let count = 5usize;
    for i in 0..count {
        let fi = i as f32;
        let phase = (particle_clock * (0.28 + (i % 3) as f32 * 0.08) + fi * 0.41).rem_euclid(1.0);
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let px = mascot.x
            + mascot.width * (0.50 + side * (0.36 + phase * 0.18))
            + (particle_clock * 1.8 + fi).sin() * 2.2;
        let py = mascot.y + mascot.height * (0.78 - phase * 0.65);
        let fade = (phase * 4.0).min(1.0) * ((1.0 - phase) * 3.0).min(1.0);
        let alpha = (fade * (if is_dark { 170.0 } else { 135.0 }) * (0.65 + energy * 0.35))
            .clamp(0.0, 225.0) as u8;
        if alpha < 10 {
            continue;
        }
        let col = if is_sweating && i % 3 == 0 {
            Rgba::new(125, 211, 252, alpha)
        } else if i % 2 == 0 {
            Rgba::new(accent.r, accent.g, accent.b, alpha)
        } else {
            Rgba::new(250, 204, 21, alpha)
        };
        let r = if i % 3 == 0 { 2.2 } else { 1.6 };
        canvas.fill_rounded_rect(RectF::new(px - r, py - r, r * 2.0, r * 2.0), r, col);
    }
}

fn draw_speech_bubble(
    canvas: &mut Canvas,
    host: &HostApi,
    mascot: RectF,
    card: RectF,
    mascot_align: u8,
    text: &str,
    alpha: f32,
    is_dark: bool,
    accent: Rgba,
) {
    if alpha <= 0.03 || text.is_empty() {
        return;
    }
    let font = 11.0_f32;
    let (tw, th) = host.measure_text(text, "", font, 600, 0, 0.0);
    let bw = (tw + 16.0).clamp(54.0, 178.0);
    let bh = (th + 8.0).clamp(21.0, 26.0);

    // Float neatly beside the chibi in the clear headroom above the candidate card
    let bx = if mascot_align == 2 {
        // Mascot on left -> bubble sits to its right
        (mascot.x + mascot.width + 4.0).min(card.x + card.width - bw - 8.0)
    } else {
        // Mascot on right or center -> bubble sits cleanly to its left
        (mascot.x - bw - 4.0).max(card.x + 8.0)
    };
    let by = (card.y - bh - 12.0).max(4.0);
    let rect = RectF::new(bx, by, bw, bh);

    let bg = if is_dark {
        Rgba::new(24, 28, 38, (238.0 * alpha) as u8)
    } else {
        Rgba::new(255, 253, 250, (246.0 * alpha) as u8)
    };
    let border = Rgba::new(accent.r, accent.g, accent.b, (185.0 * alpha) as u8);
    let fg = if is_dark {
        Rgba::new(252, 246, 238, (250.0 * alpha) as u8)
    } else {
        Rgba::new(30, 36, 48, (245.0 * alpha) as u8)
    };

    if alpha > 0.25 {
        let sa = alpha * alpha;
        canvas.draw_shadow(
            rect,
            bh * 0.5,
            0.0,
            2.0,
            6.0,
            Rgba::new(0, 0, 0, (if is_dark { 85.0 } else { 32.0 } * sa) as u8),
        );
    }
    canvas.fill_rounded_rect(rect, bh * 0.5, bg);
    canvas.stroke_rounded_rect(rect, bh * 0.5, border, 1.0);
    canvas.draw_text(
        rect,
        text.to_owned(),
        "",
        font,
        600,
        0,
        fg,
        AlignH::Center,
        AlignV::Center,
        false,
    );
}

impl ThemePlugin for FlashWorkoutTheme {
    fn metadata(&self) -> ThemeMetadata {
        ThemeMetadata {
            id: THEME_ID.into(),
            name: THEME_NAME.into(),
            version: "0.1.0".into(),
            author: THEME_AUTHOR.into(),
            description: THEME_DESC.into(),
            capabilities: capabilities::PREEDIT_STYLE
                | capabilities::DARK_MODE
                | capabilities::HOVER_FEEDBACK
                | capabilities::ANIMATED
                | capabilities::CUSTOM_SHADER
                | capabilities::SYSTEM_METRICS
                | capabilities::AUDIO,
        }
    }

    fn params_schema(&self) -> Vec<ThemeParamSpec> {
        vec![
            ThemeParamSpec {
                key: "pose_mode".into(),
                label: "锻炼模式".into(),
                description: "auto 随打字自动轮换锻炼与展示造型；或锁定单个动作便于欣赏".into(),
                kind: ThemeParamKind::Enum {
                    default: "auto".into(),
                    options: vec![
                        "auto".into(),
                        "curl".into(),
                        "press".into(),
                        "pushup".into(),
                        "flex".into(),
                    ],
                },
            },
            ThemeParamSpec {
                key: "mascot_align".into(),
                label: "顶部站位".into(),
                description: "肌肉小人站在候选条顶边的位置（right 右上 / center 居中 / left 左上）".into(),
                kind: ThemeParamKind::Enum {
                    default: "right".into(),
                    options: vec!["right".into(), "center".into(), "left".into()],
                },
            },
            ThemeParamSpec {
                key: "mascot_scale".into(),
                label: "小人尺寸".into(),
                description: "顶部肌肉小人的缩放比例（调小更轻巧）".into(),
                kind: ThemeParamKind::Number {
                    default: 1.0,
                    min: 0.65,
                    max: 1.45,
                    step: 0.05,
                },
            },
            ThemeParamSpec {
                key: "switch_keys".into(),
                label: "切姿按键数".into(),
                description: "每连续输入多少个键切换下一组锻炼动作（三组练完自动展示造型）".into(),
                kind: ThemeParamKind::Number {
                    default: 4.0,
                    min: 3.0,
                    max: 24.0,
                    step: 1.0,
                },
            },
            ThemeParamSpec {
                key: "motion_intensity".into(),
                label: "锻炼幅度".into(),
                description: "举哑铃、俯卧撑与展示造型形变强度".into(),
                kind: ThemeParamKind::Number {
                    default: 1.0,
                    min: 0.0,
                    max: 1.8,
                    step: 0.1,
                },
            },
            ThemeParamSpec {
                key: "accent_style".into(),
                label: "能量配色".into(),
                description: "候选高亮与泵感能量条配色".into(),
                kind: ThemeParamKind::Enum {
                    default: "ember".into(),
                    options: vec![
                        "ember".into(),
                        "system".into(),
                        "crimson".into(),
                        "cyan".into(),
                    ],
                },
            },
            ThemeParamSpec {
                key: "particles".into(),
                label: "闪星与粒子".into(),
                description: "开启展示造型金色闪星、能量火星与小汗珠".into(),
                kind: ThemeParamKind::Bool { default: true },
            },
            ThemeParamSpec {
                key: "speech_bubble".into(),
                label: "热血气泡".into(),
                description: "切姿、连击与展示造型时弹出简短台词气泡".into(),
                kind: ThemeParamKind::Bool { default: true },
            },
            ThemeParamSpec {
                key: "sound".into(),
                label: "健身音效".into(),
                description: "开启轻快铁片按键声、切姿弹跳与展示造型音效".into(),
                kind: ThemeParamKind::Bool { default: true },
            },
        ]
    }

    fn preedit_style(&self, is_dark: bool, _accent: Rgba) -> Option<PreeditTheme> {
        let ember = Rgba::rgb(249, 115, 22);
        if is_dark {
            Some(PreeditTheme {
                confirmed: PreeditSpanStyle {
                    underline: UnderlineKind::Single,
                    underline_color: Some(ember),
                    foreground: None,
                    background: None,
                },
                raw: PreeditSpanStyle {
                    underline: UnderlineKind::Thick,
                    underline_color: Some(Rgba::rgb(250, 204, 21)),
                    foreground: None,
                    background: None,
                },
                selected: PreeditSpanStyle {
                    underline: UnderlineKind::None,
                    underline_color: None,
                    foreground: Some(Rgba::rgb(255, 250, 240)),
                    background: Some(Rgba::rgb(194, 65, 12)),
                },
            })
        } else {
            Some(PreeditTheme {
                confirmed: PreeditSpanStyle {
                    underline: UnderlineKind::Single,
                    underline_color: Some(Rgba::rgb(234, 88, 12)),
                    foreground: None,
                    background: None,
                },
                raw: PreeditSpanStyle {
                    underline: UnderlineKind::Thick,
                    underline_color: Some(ember),
                    foreground: None,
                    background: None,
                },
                selected: PreeditSpanStyle {
                    underline: UnderlineKind::None,
                    underline_color: None,
                    foreground: Some(Rgba::rgb(124, 45, 18)),
                    background: Some(Rgba::rgb(255, 237, 213)),
                },
            })
        }
    }

    fn on_event(&self, host: &HostApi, event: &ThemeEvent) {
        if !host.param_bool("sound", true) {
            return;
        }
        match event.kind {
            ThemeEventKind::KeyInput => {
                audio::ensure_sound(host, audio::SOUND_KEY_IRON);
                let pitch = 0.94 + ((event.key_code as f32 % 9.0) * 0.018);
                let _ = host.play_sound(audio::SOUND_KEY_IRON, 0.22, pitch);
            }
            ThemeEventKind::Commit => {
                audio::ensure_sound(host, audio::SOUND_FLEX_SHINE);
                let _ = host.play_sound(audio::SOUND_FLEX_SHINE, 0.34, 1.0);
            }
            ThemeEventKind::Backspace => {
                audio::ensure_sound(host, audio::SOUND_BACKSPACE_HUFF);
                let _ = host.play_sound(audio::SOUND_BACKSPACE_HUFF, 0.20, 1.0);
            }
            ThemeEventKind::CustomHit => match event.value as u32 {
                HIT_FLEX_NOW => {
                    audio::ensure_sound(host, audio::SOUND_FLEX_SHINE);
                    let _ = host.play_sound(audio::SOUND_FLEX_SHINE, 0.42, 1.04);
                }
                HIT_NEXT_POSE | HIT_STATS_BADGE => {
                    audio::ensure_sound(host, audio::SOUND_SWITCH_POP);
                    let _ = host.play_sound(audio::SOUND_SWITCH_POP, 0.36, 1.0);
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn fit_capacity(&self, host: &HostApi, req: &LayoutRequest) -> u32 {
        if req.expanded || req.direction == CandidateDirectionAbi::Vertical {
            return req.page_size.max(1);
        }
        let font = effective_font(req.font_size);
        let card_w = fixed_card_width(req, font);
        let num_f = number_font(font);
        let num_col = host.measure_text("8", "", num_f, 600, 0, 0.0).0;

        let mut acc = CARD_PAD_X * 2.0 + COMPACT_NAV_W + 6.0;
        let mut count = 0u32;
        for c in &req.candidates {
            let flags = if c.is_emoji { text_flags::EMOJI } else { 0 };
            let (tw, _) = host.measure_text(&c.text, "", font, 500, flags, 0.0);
            let prefix = if c.number_label.is_some() {
                num_col + NUM_GAP
            } else {
                0.0
            };
            let cell_w = (tw + prefix + CELL_PAD_L + CELL_PAD_R).max(50.0);
            let gap = if count > 0 { ITEM_GAP } else { 0.0 };
            if acc + gap + cell_w > card_w && count > 0 {
                break;
            }
            acc += gap + cell_w;
            count += 1;
        }
        count.max(1)
    }

    fn layout(&self, host: &HostApi, req: &LayoutRequest) -> PluginLayoutResult {
        let compact = req.direction == CandidateDirectionAbi::Horizontal && !req.expanded;
        let font = effective_font(req.font_size);
        let num_f = number_font(font);
        let row_min = (font + 14.0).ceil();
        let columns: usize = if req.expanded { 3 } else { 1 };
        let num_col = host.measure_text("8", "", num_f, 600, 0, 0.0).0;
        let card_w = fixed_card_width(req, font);

        let mut natural_widths = Vec::with_capacity(req.candidates.len());
        for c in &req.candidates {
            let flags = if c.is_emoji { text_flags::EMOJI } else { 0 };
            let (tw, _) = host.measure_text(&c.text, "", font, 500, flags, 0.0);
            let prefix = if c.number_label.is_some() {
                num_col + NUM_GAP
            } else {
                0.0
            };
            natural_widths.push((tw + prefix + CELL_PAD_L + CELL_PAD_R).max(50.0));
        }

        // Top-perched stage: chibi feet/palms (GROUND_V) sit flush onto card top border!
        let m_size = chibi_box_size(host);
        let align = mascot_align_idx(host);
        let card_x = SHADOW_PAD;
        let card_y = (TOP_CLEARANCE + m_size * atlas::GROUND_V - 2.0).round();
        let cand_top = card_y + CARD_PAD_Y;

        let right_inset = if compact { COMPACT_NAV_W + 4.0 } else { 0.0 };
        let avail_w = (card_w - CARD_PAD_X * 2.0 - right_inset).max(120.0);
        let compact_limit = card_x + CARD_PAD_X + avail_w;

        let mut items: Vec<LaidOutItem> = Vec::with_capacity(req.candidates.len());
        let mut hit_regions: Vec<HitRegion> = Vec::with_capacity(req.candidates.len() + 10);
        let mut x = card_x + CARD_PAD_X;
        let mut y = cand_top;
        let mut row_h = row_min;
        let mut row_start = 0usize;

        for (slot, (c, nat)) in req.candidates.iter().zip(natural_widths).enumerate() {
            let cell_w = if compact {
                nat.min(avail_w)
            } else {
                (card_w - CARD_PAD_X * 2.0 - (columns - 1) as f32 * ITEM_GAP) / columns as f32
            };
            if compact && !items.is_empty() && x + cell_w > compact_limit + 0.5 {
                break;
            }
            if !compact && slot > 0 && slot % columns == 0 {
                for item in &mut items[row_start..] {
                    item.rect.height = row_h;
                }
                for reg in &mut hit_regions[row_start..] {
                    reg.rect.height = row_h;
                }
                row_start = items.len();
                x = card_x + CARD_PAD_X;
                y += row_h + ITEM_GAP;
                row_h = row_min;
            }
            let prefix = if c.number_label.is_some() {
                num_col + NUM_GAP
            } else {
                0.0
            };
            let text_avail = (cell_w - CELL_PAD_L - CELL_PAD_R - prefix).max(16.0);
            let flags = if c.is_emoji { text_flags::EMOJI } else { 0 };
            let (_, th) = host.measure_text(
                &c.text,
                "",
                font,
                500,
                flags,
                if compact { 0.0 } else { text_avail },
            );
            let h = row_min.max(th.ceil() + CELL_PAD_Y * 2.0);
            row_h = row_h.max(h);
            let rect = RectF::new(x, y, cell_w, h);
            items.push(LaidOutItem {
                rect,
                index: c.index,
                text: c.text.clone(),
                is_emoji: c.is_emoji,
                number: c.number_label.clone(),
                number_width: if c.number_label.is_some() {
                    num_col
                } else {
                    0.0
                },
            });
            hit_regions.push(HitRegion {
                rect,
                target: HitTarget::Candidate(c.index),
            });
            x += cell_w + ITEM_GAP;
        }
        for item in &mut items[row_start..] {
            item.rect.height = row_h;
        }
        for reg in &mut hit_regions[row_start..] {
            reg.rect.height = row_h;
        }

        let mut controls = Vec::new();
        let card_bottom;
        if compact {
            let nav_x = card_x + card_w - CARD_PAD_X - COMPACT_NAV_W;
            let prev_r = RectF::new(nav_x, cand_top, 18.0, row_h);
            let next_r = RectF::new(nav_x + 20.0, cand_top, 20.0, row_h);
            controls.push(LaidOutControl {
                rect: prev_r,
                text: "‹".into(),
                enabled: req.has_prev,
            });
            if req.has_prev {
                hit_regions.push(HitRegion {
                    rect: prev_r,
                    target: HitTarget::Page(-1),
                });
            }
            controls.push(LaidOutControl {
                rect: next_r,
                text: if req.has_next { "›" } else { "⌄" }.into(),
                enabled: true,
            });
            hit_regions.push(HitRegion {
                rect: next_r,
                target: if req.has_next {
                    HitTarget::Page(1)
                } else {
                    HitTarget::Expand(true)
                },
            });
            card_bottom = cand_top + row_h + CARD_PAD_Y;
        } else {
            let mut cy = y + row_h + 7.0;
            if let Some(sort) = req.sort {
                let half_w = (card_w - CARD_PAD_X * 2.0 - ITEM_GAP) * 0.5;
                for (i, (label, order)) in [
                    ("词频", CandidateSortAbi::Frequency),
                    ("部首", CandidateSortAbi::Radical),
                ]
                .into_iter()
                .enumerate()
                {
                    let r = RectF::new(
                        card_x + CARD_PAD_X + i as f32 * (half_w + ITEM_GAP),
                        cy,
                        half_w,
                        FOOTER_H,
                    );
                    controls.push(LaidOutControl {
                        rect: r,
                        text: if sort == order {
                            format!("● {label}")
                        } else {
                            label.into()
                        },
                        enabled: true,
                    });
                    hit_regions.push(HitRegion {
                        rect: r,
                        target: HitTarget::Sort(order),
                    });
                }
                cy += FOOTER_H + 3.0;
            }
            if let Some(tone) = req.tone {
                let r = RectF::new(card_x + CARD_PAD_X, cy, 58.0, FOOTER_H);
                controls.push(LaidOutControl {
                    rect: r,
                    text: format!("{tone}声"),
                    enabled: true,
                });
                hit_regions.push(HitRegion {
                    rect: r,
                    target: HitTarget::Tone(if tone < 5 { Some(tone + 1) } else { None }),
                });
            }
            let nav = [
                ("‹", req.has_prev, HitTarget::Page(-1)),
                ("›", req.has_next, HitTarget::Page(1)),
                (
                    if req.expanded { "⌃" } else { "⌄" },
                    true,
                    HitTarget::Expand(!req.expanded),
                ),
            ];
            for (i, (label, enabled, target)) in nav.into_iter().enumerate() {
                let r = RectF::new(
                    card_x + card_w - CARD_PAD_X - 78.0 + i as f32 * 26.0,
                    cy,
                    24.0,
                    FOOTER_H,
                );
                controls.push(LaidOutControl {
                    rect: r,
                    text: label.into(),
                    enabled,
                });
                if enabled {
                    hit_regions.push(HitRegion { rect: r, target });
                }
            }
            card_bottom = cy + FOOTER_H + CARD_PAD_Y;
        }

        let card_h = card_bottom - card_y;
        let card_rect = RectF::new(card_x, card_y, card_w, card_h);

        // Position top-perched chibi cleanly according to `mascot_align`
        let mx = match align {
            1 => (card_x + (card_w - m_size) * 0.5).round(),
            2 => (card_x + 16.0).round(),
            _ => (card_x + card_w - m_size - 16.0).max(card_x + 12.0).round(),
        };
        let mascot_rect = RectF::new(mx, TOP_CLEARANCE, m_size, m_size);

        // Subtle clickable mini stats badge tucked just beside the chibi's feet on the top corner
        let badge_rect = if align == 0 {
            RectF::new(card_x + card_w - 22.0, card_y - 16.0, 16.0, 16.0)
        } else {
            RectF::new(card_x + card_w - 26.0, card_y - 16.0, 16.0, 16.0)
        };

        // Non-capturing light-interaction hit regions on the chibi (account for ~27% overhead headroom):
        // 1. Head / headband zone -> click to switch next workout exercise
        let head_hit_idx = hit_regions.len() as u32;
        hit_regions.push(HitRegion {
            rect: RectF::new(
                mascot_rect.x + mascot_rect.width * 0.18,
                mascot_rect.y + mascot_rect.height * 0.22,
                mascot_rect.width * 0.64,
                mascot_rect.height * 0.34,
            ),
            target: HitTarget::Custom(HIT_NEXT_POSE),
        });

        // 2. Torso & flexing arms zone -> click to strike Bodybuilding Flex Show-Off!
        let body_hit_idx = hit_regions.len() as u32;
        hit_regions.push(HitRegion {
            rect: RectF::new(
                mascot_rect.x + mascot_rect.width * 0.10,
                mascot_rect.y + mascot_rect.height * 0.56,
                mascot_rect.width * 0.80,
                mascot_rect.height * 0.42,
            ),
            target: HitTarget::Custom(HIT_FLEX_NOW),
        });

        // 3. Mini dumbbell stats badge
        hit_regions.push(HitRegion {
            rect: badge_rect,
            target: HitTarget::Custom(HIT_STATS_BADGE),
        });

        let total_w = (card_x + card_w + SHADOW_PAD).ceil();
        let total_h = (card_bottom + SHADOW_PAD).ceil();

        let blob = WorkoutLayoutBlob {
            width: total_w,
            height: total_h,
            card_rect,
            mascot_rect,
            mascot_align: align,
            body_hit_idx,
            head_hit_idx,
            badge_rect,
            compact,
            font_size: font,
            items,
            controls,
        };

        PluginLayoutResult {
            width: total_w,
            height: total_h,
            backdrop: BackdropSpec::CustomTransparent {
                corner_radius: 0.0,
                system_shadow: false,
            },
            hit_regions,
            layout_blob: blob.encode(),
        }
    }

    fn render(&self, host: &HostApi, req: &RenderRequest, canvas: &mut Canvas) {
        let Some(blob) = WorkoutLayoutBlob::decode(&req.layout_blob) else {
            return;
        };

        let now_ms = host.now_ms();
        let is_dark = req.is_dark;
        let accent = resolved_accent(host, req.accent_rgba);
        let motion_scale = host.param_f32("motion_intensity", 1.0).clamp(0.0, 1.8);
        let pose_mode_idx = host.param_enum_index("pose_mode", 0);
        let switch_keys = host.param_f32("switch_keys", 4.0).round() as u32;
        let show_particles = host.param_bool("particles", true);
        let show_bubble = host.param_bool("speech_bubble", true);

        let hovering_mascot = req.hovered_region == Some(blob.head_hit_idx)
            || req.hovered_region == Some(blob.body_hit_idx);
        let hovering_badge = req.hovered_region == Some(blob.body_hit_idx.saturating_add(1));
        let metrics = host.system_metrics();

        let (pose, bubble) = self.rig.borrow_mut().step(
            host,
            now_ms,
            metrics,
            hovering_mascot,
            pose_mode_idx,
            switch_keys,
        );

        // Clean modern macOS gym-energy palette for both Dark & Light desktops
        let card_r = 14.0_f32;
        let (card_top, card_bot, card_border, shadow_col, text_col, num_col, hover_bg) = if is_dark {
            (
                Rgba::new(26, 29, 36, 240),
                Rgba::new(17, 19, 25, 246),
                Rgba::new(accent.r, accent.g, accent.b, 92),
                Rgba::new(0, 0, 0, 138),
                Rgba::rgb(245, 246, 250),
                Rgba::new(168, 174, 188, 225),
                Rgba::new(accent.r, accent.g, accent.b, 40),
            )
        } else {
            (
                Rgba::new(255, 253, 250, 248),
                Rgba::new(252, 245, 238, 248),
                Rgba::new(accent.r, accent.g, accent.b, 125),
                Rgba::new(40, 28, 18, 50),
                Rgba::rgb(28, 30, 38),
                Rgba::rgb(122, 114, 108),
                Rgba::new(accent.r, accent.g, accent.b, 30),
            )
        };

        // 1. Soft diffuse card shadow & sleek candidate card backdrop
        canvas.draw_shadow(blob.card_rect, card_r, 0.0, 5.0, 12.0, shadow_col);
        canvas.fill_linear_gradient(
            blob.card_rect,
            card_r,
            PointF::new(blob.card_rect.x, blob.card_rect.y),
            PointF::new(blob.card_rect.x, blob.card_rect.y + blob.card_rect.height),
            vec![(0.0, card_top), (1.0, card_bot)],
        );

        // Animated top pump-meter accent line clipped cleanly inside card
        canvas.with_clip(blob.card_rect, card_r, |c| {
            let track = RectF::new(blob.card_rect.x, blob.card_rect.y, blob.card_rect.width, 2.2);
            c.fill_rounded_rect(
                track,
                0.0,
                Rgba::new(accent.r, accent.g, accent.b, if is_dark { 38 } else { 42 }),
            );
            let fill_w = (blob.card_rect.width * (0.22 + pose.pump_progress * 0.78))
                .clamp(24.0, blob.card_rect.width);
            let meter = RectF::new(blob.card_rect.x, blob.card_rect.y, fill_w, 2.4);
            c.fill_linear_gradient(
                meter,
                0.0,
                PointF::new(meter.x, meter.y),
                PointF::new(meter.x + meter.width, meter.y),
                vec![
                    (0.0, Rgba::new(accent.r, accent.g, accent.b, 195)),
                    (0.75, Rgba::new(250, 204, 21, 235)),
                    (1.0, Rgba::new(255, 250, 220, 245)),
                ],
            );
        });
        canvas.stroke_rounded_rect(blob.card_rect, card_r, card_border, 1.0);

        // 2. Candidate items with crisp fiery amber-gold selection capsule
        let num_f = number_font(blob.font_size);
        for (slot, item) in blob.items.iter().enumerate() {
            let selected = req.current_candidate == Some(item.index);
            let hovered = req.hovered_region == Some(slot as u32);
            let r = item.rect;

            if selected {
                let pill_a = mix_rgba(accent, Rgba::rgb(251, 191, 36), 0.25);
                let pill_b = mix_rgba(accent, Rgba::rgb(234, 88, 12), 0.35);
                canvas.fill_linear_gradient(
                    r,
                    11.0,
                    PointF::new(r.x, r.y),
                    PointF::new(r.x + r.width, r.y + r.height),
                    vec![(0.0, pill_a), (1.0, pill_b)],
                );
                canvas.stroke_rounded_rect(
                    r,
                    11.0,
                    Rgba::new(255, 245, 215, if is_dark { 105 } else { 155 }),
                    0.9,
                );
            } else if hovered {
                canvas.fill_rounded_rect(r, 10.0, hover_bg);
            }

            let mut prefix = 0.0_f32;
            if let Some(num) = &item.number {
                let nr = RectF::new(r.x + CELL_PAD_L, r.y, item.number_width, r.height);
                canvas.draw_text(
                    nr,
                    num.clone(),
                    "",
                    num_f,
                    600,
                    text_flags::MONOSPACE,
                    if selected {
                        Rgba::new(255, 252, 244, 235)
                    } else {
                        num_col
                    },
                    AlignH::Center,
                    AlignV::Center,
                    false,
                );
                prefix = item.number_width + NUM_GAP;
            }

            let tr = RectF::new(
                r.x + CELL_PAD_L + prefix,
                r.y,
                (r.width - CELL_PAD_L - CELL_PAD_R - prefix).max(8.0),
                r.height,
            );
            let flags = if item.is_emoji { text_flags::EMOJI } else { 0 };
            canvas.draw_text(
                tr,
                item.text.clone(),
                "",
                blob.font_size,
                if selected { 600 } else { 500 },
                flags,
                if selected { Rgba::WHITE } else { text_col },
                AlignH::Left,
                AlignV::Center,
                !blob.compact,
            );
        }

        // 3. Navigation / sort / tone controls
        for (i, ctrl) in blob.controls.iter().enumerate() {
            let hit_idx = (blob.items.len() + i) as u32;
            let hovered = req.hovered_region == Some(hit_idx) && ctrl.enabled;
            if hovered {
                canvas.fill_rounded_rect(ctrl.rect, 7.0, hover_bg);
            }
            let c_col = if !ctrl.enabled {
                Rgba::new(num_col.r, num_col.g, num_col.b, 80)
            } else if hovered {
                accent
            } else {
                num_col
            };
            canvas.draw_text(
                ctrl.rect,
                ctrl.text.clone(),
                "",
                if blob.compact { 15.0 } else { 12.5 },
                600,
                0,
                c_col,
                AlignH::Center,
                AlignV::Center,
                false,
            );
        }

        // 4. Grounding contact shadow directly under chibi sneakers/hands on the card top border
        let shadow_w = blob.mascot_rect.width * if pose.active_pose == atlas::WorkoutPose::PushUp {
            0.76
        } else {
            0.46
        };
        let contact_shadow = RectF::new(
            blob.mascot_rect.x + (blob.mascot_rect.width - shadow_w) * 0.5,
            blob.card_rect.y - 1.5,
            shadow_w,
            4.0,
        );
        canvas.fill_rounded_rect(
            contact_shadow,
            2.0,
            Rgba::new(0, 0, 0, if is_dark { 115 } else { 52 }),
        );

        // 5. Floating workout sparks, sweat drops & flex sparkles
        if show_particles {
            draw_workout_particles(
                canvas,
                blob.mascot_rect,
                pose.particle_clock,
                accent,
                is_dark,
                pose.glow_energy,
                pose.flex_w,
                pose.is_sweating,
            );
        }

        // 6. Top-Perched Chibi Muscle Mascot via single-pass WGSL 2.5D workout shader
        let tex_key = atlas::ensure_pose_texture(host, pose.active_pose);
        let pmeta = pose.active_pose.meta();
        let shader_ok = host.ensure_shader(WORKOUT_SHADER_KEY, WORKOUT_WGSL);
        if shader_ok {
            let uniforms = [
                if pmeta.is_animated {
                    pose.anim_frame
                } else {
                    pose.rep_wave
                },
                pose.pump_impulse,
                pose.head_tilt,
                pose.pop_squash,
                pose.blink_w,
                pose.happy_w,
                pose.active_pose.shader_kind(),
                pose.glow_energy,
                pose.breath,
                pose.flex_w,
                motion_scale,
                0.78_f32, // rim_strength
                if pmeta.is_animated { -1.0 } else { pmeta.face_u0 },
                pmeta.face_v0,
                pmeta.face_uw,
                pmeta.face_vh,
            ];
            canvas.draw_shader_ext(
                WORKOUT_SHADER_KEY,
                blob.mascot_rect,
                0.0,
                0.0,
                shader_flags::PREMULTIPLIED_OUTPUT,
                tex_key,
                &uniforms,
                Rgba::TRANSPARENT,
            );
        } else if pmeta.is_animated {
            // Graceful CPU-only fallback: plays full 9-frame animated sprite sheet!
            let f = (pose.anim_frame.round() as u32).min(atlas::ANIM_FRAME_COUNT - 1);
            let col = f % atlas::ANIM_GRID_COLS;
            let row = f / atlas::ANIM_GRID_COLS;
            let ts = atlas::ANIM_TILE_SIZE as f32;
            canvas.draw_sprites(
                tex_key,
                atlas::ANIM_ATLAS_W,
                atlas::ANIM_ATLAS_H,
                Vec::new(),
                vec![SpriteInstance {
                    src: RectF::new(col as f32 * ts, row as f32 * ts, ts, ts),
                    dst: blob.mascot_rect,
                    alpha: 255,
                }],
            );
        } else {
            // Graceful CPU-only fallback: draw static crisp main chibi crop
            canvas.draw_sprites(
                tex_key,
                atlas::ATLAS_W,
                atlas::ATLAS_H,
                Vec::new(),
                vec![SpriteInstance {
                    src: RectF::new(0.0, 0.0, atlas::MAIN_SIZE as f32, atlas::MAIN_SIZE as f32),
                    dst: blob.mascot_rect,
                    alpha: 255,
                }],
            );
        }

        // 7. Tiny subtle hoverable dumbbell stats dot on the top-right corner
        if hovering_badge || hovering_mascot {
            let br = blob.badge_rect;
            let bg = if hovering_badge {
                Rgba::new(accent.r, accent.g, accent.b, 235)
            } else if is_dark {
                Rgba::new(26, 30, 40, 200)
            } else {
                Rgba::new(255, 255, 255, 225)
            };
            canvas.fill_rounded_rect(br, br.height * 0.5, bg);
            canvas.stroke_rounded_rect(
                br,
                br.height * 0.5,
                Rgba::new(accent.r, accent.g, accent.b, 170),
                0.9,
            );
            canvas.draw_text(
                br,
                "💪",
                "",
                9.0,
                600,
                text_flags::EMOJI,
                Rgba::WHITE,
                AlignH::Center,
                AlignV::Center,
                false,
            );
        }

        // 8. Ephemeral speech bubble floating beside the chibi above the candidate card
        if show_bubble && let Some(b) = bubble {
            draw_speech_bubble(
                canvas,
                host,
                blob.mascot_rect,
                blob.card_rect,
                blob.mascot_align,
                &b.text,
                b.alpha,
                is_dark,
                accent,
            );
        }
    }
}

export_theme!(FlashWorkoutTheme);
