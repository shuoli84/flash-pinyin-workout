//! Continuous workout rhythm clock, typing-driven pose cycling, bodybuilding flex show-off
//! state machine, 2nd-order spring physics, and persistent `save.bin` gym milestones.

use crate::atlas::WorkoutPose;
use flash_pinyin_theme_sdk::{HostApi, LastThemeEvent, SystemMetrics, ThemeEventKind};

const SAVE_MAGIC: [u8; 4] = *b"FPW1";

/// Non-capturing `HitTarget::Custom(u32)` actions on the top-perched chibi mascot.
pub const HIT_FLEX_NOW: u32 = 1;
pub const HIT_NEXT_POSE: u32 = 2;
pub const HIT_STATS_BADGE: u32 = 3;

#[derive(Clone, Copy, Debug)]
pub struct WorkoutUniformPose {
    pub active_pose: WorkoutPose,
    pub rep_wave: f32,
    pub anim_frame: f32,
    pub pump_impulse: f32,
    pub head_tilt: f32,
    pub pop_squash: f32,
    pub blink_w: f32,
    pub happy_w: f32,
    pub glow_energy: f32,
    pub breath: f32,
    pub flex_w: f32,
    pub pump_progress: f32,
    pub particle_clock: f32,
    pub is_sweating: bool,
}

#[derive(Clone, Debug)]
pub struct SpeechBubble {
    pub text: String,
    pub alpha: f32,
}

pub struct WorkoutRig {
    initialized_save: bool,
    last_now_ms: u64,
    last_seen_event_seq: u32,
    // Persistent workout stats (`save.bin`)
    pub total_reps: u64,
    pub flex_count: u32,
    unsaved_reps: u64,
    // Active exercise & show-off state
    exercise_pose: WorkoutPose,
    keys_in_pose: u32,
    commits_since_flex: u32,
    combo_count: u32,
    last_key_ms: u64,
    last_pose_switch_ms: u64,
    flex_until_ms: u64,
    happy_until_ms: u64,
    // Continuous monotonically integrated clocks (zero phase-jump when speed changes)
    rep_clock: f32,
    breath_clock: f32,
    particle_clock: f32,
    tempo: f32,
    // 2nd-order damped springs
    pump_pos: f32,
    pump_vel: f32,
    pop_pos: f32,
    pop_vel: f32,
    tilt_pos: f32,
    tilt_vel: f32,
    // Smooth scalar weights
    happy_w: f32,
    flex_w: f32,
    glow_energy: f32,
    // Speech bubble
    bubble_text: String,
    bubble_started_ms: u64,
    bubble_until_ms: u64,
    // Deterministic PRNG for varied callouts
    rng: u32,
}

impl Default for WorkoutRig {
    fn default() -> Self {
        Self {
            initialized_save: false,
            last_now_ms: 0,
            last_seen_event_seq: 0,
            total_reps: 0,
            flex_count: 0,
            unsaved_reps: 0,
            exercise_pose: WorkoutPose::Curl,
            keys_in_pose: 0,
            commits_since_flex: 0,
            combo_count: 0,
            last_key_ms: 0,
            last_pose_switch_ms: 0,
            flex_until_ms: 0,
            happy_until_ms: 0,
            rep_clock: 0.0,
            breath_clock: 0.0,
            particle_clock: 0.0,
            tempo: 1.0,
            pump_pos: 0.0,
            pump_vel: 0.0,
            pop_pos: 0.0,
            pop_vel: 0.0,
            tilt_pos: 0.0,
            tilt_vel: 0.0,
            happy_w: 0.0,
            flex_w: 0.0,
            glow_energy: 0.18,
            bubble_text: String::new(),
            bubble_started_ms: 0,
            bubble_until_ms: 0,
            rng: 0x7a2f_1c93,
        }
    }
}

impl WorkoutRig {
    fn next_rand_idx(&mut self, len: usize) -> usize {
        self.rng = self.rng.wrapping_mul(1664525).wrapping_add(1013904223);
        ((self.rng >> 16) as usize) % len.max(1)
    }

    pub fn ensure_save_loaded(&mut self, host: &HostApi) {
        if self.initialized_save {
            return;
        }
        self.initialized_save = true;
        if let Some(bytes) = host.load_save() {
            self.decode_save(&bytes);
        }
    }

    pub fn encode_save(&self) -> [u8; 16] {
        let mut buf = [0u8; 16];
        buf[0..4].copy_from_slice(&SAVE_MAGIC);
        buf[4..12].copy_from_slice(&self.total_reps.to_le_bytes());
        buf[12..16].copy_from_slice(&self.flex_count.to_le_bytes());
        buf
    }

    pub fn decode_save(&mut self, bytes: &[u8]) -> bool {
        if bytes.len() < 16 || bytes[0..4] != SAVE_MAGIC {
            return false;
        }
        self.total_reps = u64::from_le_bytes([
            bytes[4], bytes[5], bytes[6], bytes[7], bytes[8], bytes[9], bytes[10], bytes[11],
        ]);
        self.flex_count = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
        true
    }

    fn flush_save(&mut self, host: &HostApi) {
        let buf = self.encode_save();
        let _ = host.write_save(&buf);
        self.unsaved_reps = 0;
    }

    fn show_bubble(&mut self, now_ms: u64, duration_ms: u64, text: impl Into<String>) {
        self.bubble_text = text.into();
        self.bubble_started_ms = now_ms;
        self.bubble_until_ms = now_ms.saturating_add(duration_ms);
    }

    fn trigger_pose_switch(&mut self, now_ms: u64, announce: bool) {
        let prev = self.exercise_pose;
        self.exercise_pose = prev.next_exercise();
        self.keys_in_pose = 0;
        self.last_pose_switch_ms = now_ms;

        // Completing a full 3-exercise circuit (Curl -> Press -> PushUp) automatically
        // celebrates with a Bodybuilding Flex Show-Off before starting the next round!
        if prev == WorkoutPose::PushUp {
            self.trigger_flex_show(now_ms, 1950, Some("一套完成！展示造型✨"));
            return;
        }

        self.pop_vel += 6.2;
        self.pump_vel += 3.5;
        self.glow_energy = (self.glow_energy + 0.28).min(1.45);
        if announce {
            let line = match self.exercise_pose {
                WorkoutPose::Curl => "哑铃弯举！",
                WorkoutPose::Press => "过顶推举！",
                WorkoutPose::PushUp => "俯卧撑走起！",
                WorkoutPose::Flex => "展示造型✨",
            };
            self.show_bubble(now_ms, 1450, line);
        }
    }

    fn trigger_flex_show(&mut self, now_ms: u64, duration_ms: u64, custom_text: Option<&str>) {
        self.flex_count = self.flex_count.saturating_add(1);
        self.flex_until_ms = now_ms.saturating_add(duration_ms);
        self.happy_until_ms = now_ms.saturating_add(duration_ms);
        // Start flex show-off cleanly at Frame 0 (gather) so he sweeps triumphantly into peak flex!
        self.rep_clock = 0.18;
        self.pop_vel += 7.5;
        self.pump_vel += 5.0;
        self.glow_energy = 1.45;
        self.last_pose_switch_ms = now_ms;
        let text = if let Some(t) = custom_text {
            t.to_owned()
        } else {
            let lines = ["泵感拉满！", "展示造型✨", "再来一组！", "完美充血💪"];
            lines[self.next_rand_idx(lines.len())].to_owned()
        };
        self.show_bubble(now_ms, duration_ms.max(1600), text);
    }

    /// Consumes a single desensitized IME event from `host.last_event()`.
    pub fn ingest_event(
        &mut self,
        host: &HostApi,
        ev: LastThemeEvent,
        now_ms: u64,
        switch_keys: u32,
    ) {
        if ev.seq == self.last_seen_event_seq {
            return;
        }
        self.last_seen_event_seq = ev.seq;

        let switch_every = switch_keys.clamp(3, 24);

        match ev.kind {
            ThemeEventKind::KeyInput => {
                let left_side = matches!(
                    ev.key_code,
                    b'q' | b'w'
                        | b'e'
                        | b'r'
                        | b't'
                        | b'a'
                        | b's'
                        | b'd'
                        | b'f'
                        | b'g'
                        | b'z'
                        | b'x'
                        | b'c'
                        | b'v'
                        | b'b'
                );
                let dir = if left_side { -1.0 } else { 1.0 };

                self.total_reps = self.total_reps.saturating_add(1);
                self.unsaved_reps = self.unsaved_reps.saturating_add(1);
                self.pump_vel += 4.2;
                self.tilt_vel += dir * 0.24;
                self.tempo = (self.tempo + 0.34).min(2.65);
                self.glow_energy = (self.glow_energy + 0.14).min(1.40);

                if now_ms.saturating_sub(self.last_key_ms) < 800 {
                    self.combo_count = self.combo_count.saturating_add(1);
                } else {
                    self.combo_count = 1;
                }
                self.last_key_ms = now_ms;

                // Every 3 exercises (or 14-key combo) triggers a celebratory Flex Show-Off!
                if self.combo_count > 0 && self.combo_count % 14 == 0 {
                    self.exercise_pose = self.exercise_pose.next_exercise();
                    self.keys_in_pose = 0;
                    self.trigger_flex_show(now_ms, 2000, Some("泵感拉满！秀一下✨"));
                    self.flush_save(host);
                } else {
                    self.keys_in_pose = self.keys_in_pose.saturating_add(1);
                    if self.keys_in_pose >= switch_every {
                        self.flex_until_ms = 0;
                        self.trigger_pose_switch(now_ms, true);
                    }
                }
            }
            ThemeEventKind::Backspace => {
                self.pump_vel -= 2.4;
                self.tilt_vel -= 0.28;
                self.pop_vel += 2.2;
                if self.combo_count >= 5 {
                    self.show_bubble(now_ms, 1300, "重来一组！");
                }
                self.combo_count = 0;
            }
            ThemeEventKind::Commit => {
                let chars = (ev.value.max(1) as u64).min(64);
                let prev_milestone = self.total_reps / 100;
                self.total_reps = self.total_reps.saturating_add(chars);
                self.unsaved_reps = self.unsaved_reps.saturating_add(chars);
                let next_milestone = self.total_reps / 100;
                self.commits_since_flex = self.commits_since_flex.saturating_add(1);

                // Committing a phrase (>= 2 chars) or every 2 commits triggers Flex Show-Off!
                if next_milestone > prev_milestone && self.total_reps >= 100 {
                    self.exercise_pose = self.exercise_pose.next_exercise();
                    self.keys_in_pose = 0;
                    let msg = format!("累计 {} 组！展示造型✨", self.total_reps);
                    self.trigger_flex_show(now_ms, 2400, Some(&msg));
                    self.commits_since_flex = 0;
                    self.flush_save(host);
                } else if chars >= 2 || self.commits_since_flex >= 2 {
                    self.exercise_pose = self.exercise_pose.next_exercise();
                    self.keys_in_pose = 0;
                    self.commits_since_flex = 0;
                    self.trigger_flex_show(now_ms, 1750, None);
                    if self.unsaved_reps >= 20 {
                        self.flush_save(host);
                    }
                } else {
                    self.happy_until_ms = now_ms.saturating_add(950);
                    self.pop_vel += 4.2;
                    self.glow_energy = (self.glow_energy + 0.32).min(1.40);
                    if self.unsaved_reps >= 20 {
                        self.flush_save(host);
                    }
                }
            }
            ThemeEventKind::CandidateMove | ThemeEventKind::Page => {
                self.pump_vel += 1.8;
                self.tilt_vel += 0.14;
                // Selecting across candidates during PushUp or near end of set also nudges set completion
                self.keys_in_pose = self.keys_in_pose.saturating_add(1);
                if self.keys_in_pose >= switch_every {
                    self.flex_until_ms = 0;
                    self.trigger_pose_switch(now_ms, true);
                }
            }
            ThemeEventKind::CustomHit => match ev.value as u32 {
                HIT_FLEX_NOW => {
                    self.trigger_flex_show(now_ms, 2400, None);
                    self.flush_save(host);
                }
                HIT_NEXT_POSE => {
                    self.flex_until_ms = 0;
                    self.trigger_pose_switch(now_ms, true);
                }
                HIT_STATS_BADGE => {
                    self.happy_until_ms = now_ms.saturating_add(2200);
                    self.pop_vel += 4.0;
                    self.show_bubble(
                        now_ms,
                        2500,
                        format!("撸铁 {} 次 · 造型 {} 次", self.total_reps, self.flex_count),
                    );
                }
                _ => {}
            },
            _ => {}
        }
    }

    /// Steps physics springs, continuous workout cycle, and resolves the current pose & uniforms.
    ///
    /// `pose_mode_idx`: 0 = Auto (typing-driven), 1 = Curl, 2 = Press, 3 = PushUp, 4 = Flex.
    pub fn step(
        &mut self,
        host: &HostApi,
        now_ms: u64,
        metrics: SystemMetrics,
        hovering_mascot: bool,
        pose_mode_idx: usize,
        switch_keys: u32,
    ) -> (WorkoutUniformPose, Option<SpeechBubble>) {
        self.ensure_save_loaded(host);
        if let Some(ev) = host.last_event() {
            self.ingest_event(host, ev, now_ms, switch_keys);
        }

        let dt = if self.last_now_ms == 0 || now_ms <= self.last_now_ms {
            self.last_now_ms = now_ms;
            0.016_f32
        } else {
            let d = ((now_ms - self.last_now_ms) as f32 / 1000.0).clamp(0.001, 0.05);
            self.last_now_ms = now_ms;
            d
        };
        let t = now_ms as f32 / 1000.0;

        // Gentle idle showcase rotation when user hasn't typed for > 6.5s so the character
        // genuinely keeps varying his workout routine continuously!
        if pose_mode_idx == 0 && now_ms >= self.flex_until_ms {
            let idle_for = now_ms.saturating_sub(self.last_key_ms.max(self.last_pose_switch_ms));
            if self.last_key_ms == 0 && now_ms > 0 {
                // During offline animated previews (no key events): cycle smoothly every 1.1s
                // so the preview GIF/WebP shows workout + pose switch + flex show-off!
                let slot = ((now_ms / 1100) % 4) as usize;
                let desired = match slot {
                    0 => WorkoutPose::Curl,
                    1 => WorkoutPose::Press,
                    2 => WorkoutPose::PushUp,
                    _ => WorkoutPose::Flex,
                };
                if desired != self.exercise_pose && !(desired == WorkoutPose::Flex && now_ms < self.flex_until_ms) {
                    if desired == WorkoutPose::Flex {
                        self.flex_until_ms = now_ms.saturating_add(1050);
                        self.happy_until_ms = now_ms.saturating_add(1050);
                        self.pop_vel += 5.6;
                        self.glow_energy = 1.35;
                    } else {
                        self.exercise_pose = desired;
                        self.pop_vel += 4.8;
                    }
                    self.last_pose_switch_ms = now_ms;
                }
            } else if idle_for >= 7500 {
                self.trigger_pose_switch(now_ms, false);
            }
        }

        // Resolve final active pose (auto vs user-locked pose)
        let active_pose = match pose_mode_idx {
            1 => WorkoutPose::Curl,
            2 => WorkoutPose::Press,
            3 => WorkoutPose::PushUp,
            4 => WorkoutPose::Flex,
            _ => {
                if now_ms < self.flex_until_ms {
                    WorkoutPose::Flex
                } else {
                    self.exercise_pose
                }
            }
        };
        let is_flex = active_pose == WorkoutPose::Flex;

        // Smooth tempo decay back toward steady baseline workout cadence (~1.05x)
        let target_tempo = if is_flex {
            1.35
        } else if hovering_mascot {
            1.45
        } else {
            1.0
        };
        self.tempo += (target_tempo - self.tempo) * (dt * 2.2).min(1.0);

        // Monotonic workout clocks (never jump when tempo changes)
        let base_hz = match active_pose {
            WorkoutPose::Curl => 4.5,   // ~1.40s full 16-step alternating L<->R curl
            WorkoutPose::Press => 4.2,  // ~1.50s full 16-step rack -> overhead lockout press
            WorkoutPose::PushUp => 4.6, // ~1.36s full 16-step push-up loop
            WorkoutPose::Flex => 4.4,   // ~1.42s full 16-step gather -> peak sparkle flex show-off
        };
        self.rep_clock += dt * base_hz * self.tempo;
        self.breath_clock += dt * 2.1;
        self.particle_clock += dt * (1.0 + self.glow_energy * 0.45);
        let rep_wave = self.rep_clock.sin();
        // Smooth ping-pong [0.0 ..= 8.0] easing gently at endpoints (0 and 8) for any 9-frame sprite sheet
        let anim_u = (0.5 - 0.5 * self.rep_clock.cos()).clamp(0.0, 1.0);
        let anim_frame = anim_u * ((crate::atlas::ANIM_FRAME_COUNT - 1) as f32);
        let breath = self.breath_clock.sin();

        // 2nd-order damped springs
        let pump_acc = (0.0 - self.pump_pos) * 58.0 - self.pump_vel * 8.4;
        self.pump_vel += pump_acc * dt;
        self.pump_pos = (self.pump_pos + self.pump_vel * dt).clamp(-0.6, 1.4);

        let pop_target = if hovering_mascot { 0.14 } else { 0.0 };
        let pop_acc = (pop_target - self.pop_pos) * 86.0 - self.pop_vel * 10.2;
        self.pop_vel += pop_acc * dt;
        self.pop_pos = (self.pop_pos + self.pop_vel * dt).clamp(-0.35, 1.15);

        let idle_tilt = (t * 1.15).sin() * 0.024;
        let tilt_acc = (idle_tilt - self.tilt_pos) * 44.0 - self.tilt_vel * 7.6;
        self.tilt_vel += tilt_acc * dt;
        self.tilt_pos = (self.tilt_pos + self.tilt_vel * dt).clamp(-0.095, 0.095);

        // Smooth expression & flex glow weights
        let base_glow = if is_flex {
            1.15
        } else if hovering_mascot {
            0.52
        } else {
            0.18
        };
        self.glow_energy += (base_glow - self.glow_energy) * (dt * 2.6).min(1.0);

        let flex_target = if is_flex { 1.0 } else { 0.0 };
        self.flex_w += (flex_target - self.flex_w) * (dt * 11.0).min(1.0);

        let happy_target = if now_ms < self.happy_until_ms || is_flex || hovering_mascot {
            1.0
        } else {
            0.0
        };
        self.happy_w += (happy_target - self.happy_w) * (dt * 12.0).min(1.0);

        // Periodic natural chibi blink (suppressed while flexing/happy)
        let blink_w = if self.happy_w > 0.35 {
            0.0
        } else {
            let period = 3.9_f32;
            let cycle_idx = (t / period) as u32;
            let phase = t % period;
            let single = eval_blink_pulse(phase, period - 0.22, 0.16);
            let double = if cycle_idx % 3 == 2 {
                eval_blink_pulse(phase, period - 0.46, 0.14)
            } else {
                0.0
            };
            single.max(double)
        };

        // System telemetry easter eggs
        let is_hot = metrics.temp_celsius().is_some_and(|c| c >= 76.0);
        let is_late_night = metrics
            .local_time_hm()
            .is_some_and(|(h, m)| (h == 23 && m >= 30) || h < 5);

        // Speech bubble with smooth fade-in / fade-out
        let bubble = if now_ms < self.bubble_until_ms && !self.bubble_text.is_empty() {
            let age = now_ms.saturating_sub(self.bubble_started_ms) as f32 / 1000.0;
            let rem = self.bubble_until_ms.saturating_sub(now_ms) as f32 / 1000.0;
            let fade_in = (age / 0.14).clamp(0.0, 1.0);
            let fade_out = (rem / 0.28).clamp(0.0, 1.0);
            Some(SpeechBubble {
                text: self.bubble_text.clone(),
                alpha: fade_in * fade_out,
            })
        } else if is_hot && now_ms > 1000 && ((now_ms / 18_000) % 2 == 0) && self.bubble_until_ms == 0 {
            Some(SpeechBubble {
                text: "燃脂模式🔥 练热了".into(),
                alpha: 0.92,
            })
        } else if is_late_night
            && now_ms > 2000
            && ((now_ms / 24_000) % 3 == 0)
            && self.bubble_until_ms == 0
        {
            Some(SpeechBubble {
                text: "深夜加练注意休息💪".into(),
                alpha: 0.88,
            })
        } else {
            None
        };

        let switch_every = switch_keys.clamp(3, 24) as f32;
        let pump_progress = if is_flex {
            1.0
        } else {
            (self.keys_in_pose as f32 / switch_every).clamp(0.0, 1.0)
        };

        let pose = WorkoutUniformPose {
            active_pose,
            rep_wave,
            anim_frame,
            pump_impulse: self.pump_pos,
            head_tilt: self.tilt_pos,
            pop_squash: self.pop_pos,
            blink_w,
            happy_w: self.happy_w,
            glow_energy: self.glow_energy,
            breath,
            flex_w: self.flex_w,
            pump_progress,
            particle_clock: self.particle_clock,
            is_sweating: is_hot || self.tempo > 1.35 || active_pose == WorkoutPose::PushUp,
        };
        (pose, bubble)
    }
}

fn eval_blink_pulse(phase: f32, start: f32, dur: f32) -> f32 {
    if phase < start || phase > start + dur {
        return 0.0;
    }
    let u = (phase - start) / dur;
    if u < 0.40 {
        (u / 0.40).clamp(0.0, 1.0)
    } else if u < 0.60 {
        1.0
    } else {
        (1.0 - (u - 0.60) / 0.40).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_roundtrip_preserves_stats() {
        let mut rig = WorkoutRig::default();
        rig.total_reps = 12345;
        rig.flex_count = 77;
        let bytes = rig.encode_save();

        let mut loaded = WorkoutRig::default();
        assert!(loaded.decode_save(&bytes));
        assert_eq!(loaded.total_reps, 12345);
        assert_eq!(loaded.flex_count, 77);
    }

    #[test]
    fn typing_cycles_exercises_and_triggers_flex_on_combo() {
        let mut rig = WorkoutRig::default();
        assert_eq!(rig.exercise_pose, WorkoutPose::Curl);

        // Simulate 4 keystrokes with switch_keys = 4 -> should switch Curl -> Press
        for i in 1..=4u32 {
            rig.keys_in_pose += 1;
            if rig.keys_in_pose >= 4 {
                rig.trigger_pose_switch(u64::from(i) * 100, true);
            }
        }
        assert_eq!(rig.exercise_pose, WorkoutPose::Press);

        // Next switch -> PushUp
        rig.trigger_pose_switch(1000, true);
        assert_eq!(rig.exercise_pose, WorkoutPose::PushUp);

        // Completing PushUp finishes the 3-exercise set -> celebrates with Flex Show-Off & resets next exercise to Curl!
        rig.trigger_pose_switch(2000, true);
        assert_eq!(rig.exercise_pose, WorkoutPose::Curl);
        assert_eq!(rig.flex_until_ms, 3950);
        assert_eq!(rig.flex_count, 1);

        // Manual flex show-off increments flex_count again
        rig.trigger_flex_show(4000, 1800, None);
        assert_eq!(rig.flex_until_ms, 5800);
        assert_eq!(rig.flex_count, 2);
    }
}
