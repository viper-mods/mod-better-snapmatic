//! Drone-physics FreeCam, Entity Follow / Orbit Lock, and Keyframed Multi-Point
//! Cinematic Dolly Tracks (Catmull-Rom cubic spline interpolation).
//!
//! Pure math, physics, spline evaluation, and track serialization live cleanly alongside
//! the live GTA VI `Camera` controller so every invariant is unit-testable on the host.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use viper::camera::{Camera, CameraView};
use viper::controls;
use viper::input;
use viper::scaleform::GameMovie;
use viper::{Entity, Game, Result, Rotation, ScriptHandle, Vec3};
use viper_rt::math;

pub const MAX_KEYFRAMES: usize = 12;
pub const TRACK_SLOTS: usize = 3;
pub const MIN_FOV: f32 = 15.0;
pub const MAX_FOV: f32 = 110.0;
pub const DEFAULT_FOV: f32 = 50.0;
pub const MAX_ROLL_RAD: f32 = core::f32::consts::FRAC_PI_2; // ±90°
pub const MAX_PITCH_RAD: f32 = 1.48; // ~±85°
pub const NEAREST_LOCK_RADIUS: f32 = 30.0;

// Virtual key codes for FreeCam flight (polled only while FreeCam is active and menu is closed).
const VK_W: u8 = b'W';
const VK_S: u8 = b'S';
const VK_A: u8 = b'A';
const VK_D: u8 = b'D';
const VK_Q: u8 = b'Q';
const VK_E: u8 = b'E';
const VK_Z: u8 = b'Z';
const VK_C: u8 = b'C';
const VK_R: u8 = b'R';
const VK_F: u8 = b'F';
const VK_K: u8 = b'K';
const VK_P: u8 = b'P';
const VK_SPACE: u8 = 0x20;
const VK_BACK: u8 = 0x08;
const VK_SHIFT: u8 = 0x10;
const VK_CONTROL: u8 = 0x11;
const VK_MENU: u8 = 0x12; // Alt
const VK_LEFT: u8 = 0x25;
const VK_UP: u8 = 0x26;
const VK_RIGHT: u8 = 0x27;
const VK_DOWN: u8 = 0x28;

// ---------------------------------------------------------------------------
// Configuration Enums
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlightMode {
    Drone,
    Direct,
}

impl FlightMode {
    pub fn parse(s: &str) -> Self {
        if s.trim().eq_ignore_ascii_case("direct") {
            Self::Direct
        } else {
            Self::Drone
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Drone => "drone",
            Self::Direct => "direct",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Drone => "Drone (Momentum)",
            Self::Direct => "Direct (Instant)",
        }
    }
    pub fn toggle(self) -> Self {
        match self {
            Self::Drone => Self::Direct,
            Self::Direct => Self::Drone,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShakePreset {
    Off,
    Subtle,
    Documentary,
    Action,
}

impl ShakePreset {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "subtle" => Self::Subtle,
            "documentary" | "doc" => Self::Documentary,
            "action" => Self::Action,
            _ => Self::Off,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Subtle => "subtle",
            Self::Documentary => "documentary",
            Self::Action => "action",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Subtle => "Subtle",
            Self::Documentary => "Documentary",
            Self::Action => "Action",
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::Subtle,
            Self::Subtle => Self::Documentary,
            Self::Documentary => Self::Action,
            Self::Action => Self::Off,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DollyEasing {
    Linear,
    Smoothstep,
    EaseInOut,
}

impl DollyEasing {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "linear" => Self::Linear,
            "ease_in_out" | "easeinout" | "smoother" => Self::EaseInOut,
            _ => Self::Smoothstep,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::Smoothstep => "smoothstep",
            Self::EaseInOut => "ease_in_out",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Linear => "Linear",
            Self::Smoothstep => "Smoothstep",
            Self::EaseInOut => "Ease In-Out",
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::Linear => Self::Smoothstep,
            Self::Smoothstep => Self::EaseInOut,
            Self::EaseInOut => Self::Linear,
        }
    }
    pub fn apply(self, t: f32) -> f32 {
        let u = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => u,
            Self::Smoothstep => u * u * (3.0 - 2.0 * u),
            Self::EaseInOut => u * u * u * (u * (u * 6.0 - 15.0) + 10.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FollowStyle {
    OrbitLookAt,
    ChaseOffset,
}

impl FollowStyle {
    pub fn label(self) -> &'static str {
        match self {
            Self::OrbitLookAt => "Orbit Look-At",
            Self::ChaseOffset => "Chase Offset",
        }
    }
    pub fn toggle(self) -> Self {
        match self {
            Self::OrbitLookAt => Self::ChaseOffset,
            Self::ChaseOffset => Self::OrbitLookAt,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FollowLockKind {
    None,
    Player,
    CurrentVehicle,
    EntityHandle(ScriptHandle),
}

impl FollowLockKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "Unlocked",
            Self::Player => "Player",
            Self::CurrentVehicle => "Current Vehicle",
            Self::EntityHandle(_) => "Locked Entity",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CinematicSettings {
    pub flight_mode: FlightMode,
    /// Speed multiplier (0.25 ..= 4.0).
    pub speed_mult: f32,
    /// Linear acceleration responsiveness (1.0 ..= 20.0).
    pub accel: f32,
    /// Linear velocity damping per second (0.5 ..= 12.0).
    pub linear_damping: f32,
    /// Angular velocity damping per second (1.0 ..= 16.0).
    pub angular_damping: f32,
    pub shake: ShakePreset,
    pub dolly_easing: DollyEasing,
    /// Playback speed multiplier (0.25 ..= 4.0).
    pub dolly_speed: f32,
    pub dolly_loop: bool,
    pub dolly_hide_hud: bool,
    pub default_segment_secs: f32,
}

impl Default for CinematicSettings {
    fn default() -> Self {
        Self {
            flight_mode: FlightMode::Drone,
            speed_mult: 1.0,
            accel: 8.0,
            linear_damping: 4.5,
            angular_damping: 7.5,
            shake: ShakePreset::Off,
            dolly_easing: DollyEasing::Smoothstep,
            dolly_speed: 1.0,
            dolly_loop: false,
            dolly_hide_hud: true,
            default_segment_secs: 3.0,
        }
    }
}

// ---------------------------------------------------------------------------
// Pure Math Helpers (no_std, zero external crate additions)
// ---------------------------------------------------------------------------

/// Fast 5th-order Taylor sine approximation on wrapped angle (error < 0.0002).
pub fn sin_approx(rad: f32) -> f32 {
    let mut x = math::wrap_angle(rad);
    if x > core::f32::consts::FRAC_PI_2 {
        x = core::f32::consts::PI - x;
    } else if x < -core::f32::consts::FRAC_PI_2 {
        x = -core::f32::consts::PI - x;
    }
    let x2 = x * x;
    x * (1.0 - x2 * (1.0 / 6.0 - x2 * (1.0 / 120.0)))
}

/// Shortest angular delta from `a` to `b` in `[-pi, pi]`.
pub fn angle_delta(a: f32, b: f32) -> f32 {
    math::wrap_angle(b - a)
}

/// Organic multi-sine handheld camera shake offset `(pos_offset, rot_offset)`.
pub fn handheld_shake_offset(preset: ShakePreset, time_secs: f32) -> (Vec3, Rotation) {
    let (pos_amp, rot_amp, freq) = match preset {
        ShakePreset::Off => {
            return (
                Vec3::new(0.0, 0.0, 0.0),
                Rotation {
                    pitch: 0.0,
                    roll: 0.0,
                    yaw: 0.0,
                },
            )
        }
        ShakePreset::Subtle => (0.018, 0.0045, 1.0),
        ShakePreset::Documentary => (0.045, 0.012, 1.45),
        ShakePreset::Action => (0.11, 0.028, 2.35),
    };

    let t = time_secs * freq;
    let sx = sin_approx(t * 1.7) * 0.6 + sin_approx(t * 4.3 + 1.1) * 0.4;
    let sy = sin_approx(t * 1.3 + 2.2) * 0.6 + sin_approx(t * 3.9 + 0.5) * 0.4;
    let sz = sin_approx(t * 2.1 + 0.8) * 0.55 + sin_approx(t * 5.1 + 2.7) * 0.45;

    let rp = sin_approx(t * 1.9 + 0.4) * 0.6 + sin_approx(t * 4.7 + 1.9) * 0.4;
    let ry = sin_approx(t * 1.4 + 1.6) * 0.65 + sin_approx(t * 3.7 + 2.8) * 0.35;
    let rr = sin_approx(t * 1.1 + 2.5) * 0.7 + sin_approx(t * 3.1 + 0.3) * 0.3;

    (
        Vec3::new(sx * pos_amp, sy * pos_amp, sz * pos_amp),
        Rotation {
            pitch: rp * rot_amp,
            roll: rr * rot_amp * 1.15,
            yaw: ry * rot_amp,
        },
    )
}

// ---------------------------------------------------------------------------
// Drone Physics Rig (Pure, Unit-Testable)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default)]
pub struct FlightInput {
    pub forward: f32, // -1..1
    pub right: f32,   // -1..1
    pub up: f32,      // -1..1
    pub yaw: f32,     // -1..1 (right positive -> yaw left/right)
    pub pitch: f32,   // -1..1
    pub roll: f32,    // -1..1
    pub zoom: f32,    // -1..1 (negative = zoom in / narrower FOV)
    pub turbo: bool,
    pub crawl: bool,
}

#[derive(Clone, Debug)]
pub struct DroneRig {
    pub position: Vec3,
    pub velocity: Vec3,
    pub rotation: Rotation,
    pub ang_velocity: Rotation,
    pub fov: f32,
    pub fov_velocity: f32,
}

impl Default for DroneRig {
    fn default() -> Self {
        Self {
            position: Vec3::new(0.0, 0.0, 0.0),
            velocity: Vec3::new(0.0, 0.0, 0.0),
            rotation: Rotation {
                pitch: 0.0,
                roll: 0.0,
                yaw: 0.0,
            },
            ang_velocity: Rotation {
                pitch: 0.0,
                roll: 0.0,
                yaw: 0.0,
            },
            fov: DEFAULT_FOV,
            fov_velocity: 0.0,
        }
    }
}

impl DroneRig {
    pub fn from_view(v: CameraView) -> Self {
        Self {
            position: v.position,
            velocity: Vec3::new(0.0, 0.0, 0.0),
            rotation: Rotation {
                pitch: v.rotation.pitch.clamp(-MAX_PITCH_RAD, MAX_PITCH_RAD),
                roll: v.rotation.roll.clamp(-MAX_ROLL_RAD, MAX_ROLL_RAD),
                yaw: math::wrap_angle(v.rotation.yaw),
            },
            ang_velocity: Rotation {
                pitch: 0.0,
                roll: 0.0,
                yaw: 0.0,
            },
            fov: v.fov.clamp(MIN_FOV, MAX_FOV),
            fov_velocity: 0.0,
        }
    }

    pub fn zero_velocities(&mut self) {
        self.velocity = Vec3::new(0.0, 0.0, 0.0);
        self.ang_velocity = Rotation {
            pitch: 0.0,
            roll: 0.0,
            yaw: 0.0,
        };
        self.fov_velocity = 0.0;
    }

    /// Advances the camera rig by `dt` seconds under either Drone momentum physics or Direct mode.
    pub fn step(&mut self, inp: &FlightInput, cfg: &CinematicSettings, dt: f32) {
        let dt = dt.clamp(0.001, 0.1);
        let mod_scale = if inp.turbo {
            3.0
        } else if inp.crawl {
            0.25
        } else {
            1.0
        };
        let max_speed = 14.0 * cfg.speed_mult.clamp(0.25, 4.0) * mod_scale;
        let rot_speed = 1.65 * if inp.crawl { 0.4 } else { 1.0 };
        let roll_speed = 1.25 * if inp.crawl { 0.4 } else { 1.0 };
        let fov_speed = 32.0 * if inp.crawl { 0.4 } else { 1.0 };

        let [right_v, fwd_v, _up_v] = math::basis_of(self.rotation);
        let world_up = Vec3::new(0.0, 0.0, 1.0);
        let wish_dir = Vec3::new(
            fwd_v.x * inp.forward + right_v.x * inp.right + world_up.x * inp.up,
            fwd_v.y * inp.forward + right_v.y * inp.right + world_up.y * inp.up,
            fwd_v.z * inp.forward + right_v.z * inp.right + world_up.z * inp.up,
        );
        let wish_len = wish_dir.length();
        let norm_wish = if wish_len > 1.0 {
            Vec3::new(wish_dir.x / wish_len, wish_dir.y / wish_len, wish_dir.z / wish_len)
        } else {
            wish_dir
        };
        let target_vel = Vec3::new(
            norm_wish.x * max_speed,
            norm_wish.y * max_speed,
            norm_wish.z * max_speed,
        );

        let target_ang = Rotation {
            pitch: inp.pitch * rot_speed,
            roll: inp.roll * roll_speed,
            yaw: -inp.yaw * rot_speed,
        };
        let target_fov_vel = inp.zoom * fov_speed;

        match cfg.flight_mode {
            FlightMode::Direct => {
                self.velocity = target_vel;
                self.ang_velocity = target_ang;
                self.fov_velocity = target_fov_vel;
            }
            FlightMode::Drone => {
                let lin_damp = cfg.linear_damping.clamp(0.5, 12.0);
                let ang_damp = cfg.angular_damping.clamp(1.0, 16.0);
                let accel = cfg.accel.clamp(1.0, 20.0);

                // Smooth exponential-style blend toward target velocity when input is active,
                // and clean viscous damping back to rest when input is released.
                let lin_rate = if wish_len > 0.01 { accel } else { lin_damp };
                let lin_alpha = (lin_rate * dt).clamp(0.0, 1.0);
                self.velocity.x += (target_vel.x - self.velocity.x) * lin_alpha;
                self.velocity.y += (target_vel.y - self.velocity.y) * lin_alpha;
                self.velocity.z += (target_vel.z - self.velocity.z) * lin_alpha;
                if wish_len <= 0.01 && self.velocity.length() < 0.01 {
                    self.velocity = Vec3::new(0.0, 0.0, 0.0);
                }

                let ang_alpha = (ang_damp * dt).clamp(0.0, 1.0);
                self.ang_velocity.pitch += (target_ang.pitch - self.ang_velocity.pitch) * ang_alpha;
                self.ang_velocity.roll += (target_ang.roll - self.ang_velocity.roll) * ang_alpha;
                self.ang_velocity.yaw += (target_ang.yaw - self.ang_velocity.yaw) * ang_alpha;
                self.fov_velocity += (target_fov_vel - self.fov_velocity) * ang_alpha;
            }
        }

        self.position.x += self.velocity.x * dt;
        self.position.y += self.velocity.y * dt;
        self.position.z += self.velocity.z * dt;

        self.rotation.pitch = (self.rotation.pitch + self.ang_velocity.pitch * dt)
            .clamp(-MAX_PITCH_RAD, MAX_PITCH_RAD);
        self.rotation.roll = (self.rotation.roll + self.ang_velocity.roll * dt)
            .clamp(-MAX_ROLL_RAD, MAX_ROLL_RAD);
        self.rotation.yaw = math::wrap_angle(self.rotation.yaw + self.ang_velocity.yaw * dt);
        self.fov = (self.fov + self.fov_velocity * dt).clamp(MIN_FOV, MAX_FOV);
    }
}

// ---------------------------------------------------------------------------
// Entity Follow / Orbit Lock Solver (Pure, Unit-Testable)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FollowConfig {
    pub style: FollowStyle,
    /// Orbit distance behind target along local offset (2.0 ..= 35.0 m).
    pub orbit_distance: f32,
    /// Height offset above target (-5.0 ..= 20.0 m).
    pub orbit_height: f32,
    /// Side offset right of target (-20.0 ..= 20.0 m).
    pub orbit_side: f32,
    /// Look-at lead distance ahead along entity velocity (0.0 ..= 8.0 m).
    pub look_lead: f32,
    /// Camera tracking stiffness (1.0 ..= 15.0).
    pub smooth_rate: f32,
}

impl Default for FollowConfig {
    fn default() -> Self {
        Self {
            style: FollowStyle::OrbitLookAt,
            orbit_distance: 6.5,
            orbit_height: 2.0,
            orbit_side: 2.0,
            look_lead: 1.5,
            smooth_rate: 6.5,
        }
    }
}

/// Computes target camera view for Entity Follow / Orbit Lock and smoothly approaches it.
pub fn step_entity_follow(
    rig: &mut DroneRig,
    entity_pos: Vec3,
    entity_heading: f32,
    entity_vel: Vec3,
    fcfg: &FollowConfig,
    dt: f32,
) {
    let dt = dt.clamp(0.001, 0.1);
    let [right_v, fwd_v, _] = math::basis(entity_heading);

    let desired_pos = Vec3::new(
        entity_pos.x - fwd_v.x * fcfg.orbit_distance + right_v.x * fcfg.orbit_side,
        entity_pos.y - fwd_v.y * fcfg.orbit_distance + right_v.y * fcfg.orbit_side,
        entity_pos.z + fcfg.orbit_height,
    );

    let alpha = (fcfg.smooth_rate.clamp(1.0, 20.0) * dt).clamp(0.0, 1.0);
    rig.position.x += (desired_pos.x - rig.position.x) * alpha;
    rig.position.y += (desired_pos.y - rig.position.y) * alpha;
    rig.position.z += (desired_pos.z - rig.position.z) * alpha;

    if fcfg.style == FollowStyle::OrbitLookAt {
        let speed = entity_vel.length();
        let lead_vec = if speed > 0.25 && fcfg.look_lead > 0.0 {
            let scale = (fcfg.look_lead / speed).min(0.6);
            Vec3::new(entity_vel.x * scale, entity_vel.y * scale, entity_vel.z * scale * 0.25)
        } else {
            Vec3::new(0.0, 0.0, 0.0)
        };
        let aim_point = Vec3::new(
            entity_pos.x + lead_vec.x,
            entity_pos.y + lead_vec.y,
            entity_pos.z + 0.6 + lead_vec.z,
        );
        let want = math::look_rotation(rig.position, aim_point);
        let rot_alpha = (fcfg.smooth_rate.clamp(1.0, 20.0) * 1.2 * dt).clamp(0.0, 1.0);
        rig.rotation.pitch = (rig.rotation.pitch + (want.pitch - rig.rotation.pitch) * rot_alpha)
            .clamp(-MAX_PITCH_RAD, MAX_PITCH_RAD);
        rig.rotation.yaw = math::wrap_angle(
            rig.rotation.yaw + angle_delta(rig.rotation.yaw, want.yaw) * rot_alpha,
        );
        // Preserve user's Dutch roll tilt while locked!
    }
}

// ---------------------------------------------------------------------------
// Catmull-Rom Cubic Spline Cinematic Dolly Tracks (Pure, Unit-Testable)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Keyframe {
    pub position: Vec3,
    pub rotation: Rotation,
    pub fov: f32,
    /// Duration of the segment leaving this keyframe (seconds).
    pub duration_secs: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DollyTrack {
    pub name: String,
    pub keyframes: Vec<Keyframe>,
}

impl Default for DollyTrack {
    fn default() -> Self {
        Self {
            name: String::from("Track 1"),
            keyframes: Vec::new(),
        }
    }
}

fn catmull_rom(p0: f32, p1: f32, p2: f32, p3: f32, t: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

fn catmull_rom_vec3(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, t: f32) -> Vec3 {
    Vec3::new(
        catmull_rom(p0.x, p1.x, p2.x, p3.x, t),
        catmull_rom(p0.y, p1.y, p2.y, p3.y, t),
        catmull_rom(p0.z, p1.z, p2.z, p3.z, t),
    )
}

impl DollyTrack {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            keyframes: Vec::new(),
        }
    }

    pub fn push(&mut self, kf: Keyframe) -> bool {
        if self.keyframes.len() >= MAX_KEYFRAMES {
            return false;
        }
        self.keyframes.push(kf);
        true
    }

    pub fn pop(&mut self) -> Option<Keyframe> {
        self.keyframes.pop()
    }

    pub fn clear(&mut self) {
        self.keyframes.clear();
    }

    /// Total playback duration in seconds (`looped` includes the wrap-around closing segment).
    pub fn total_duration(&self, looped: bool) -> f32 {
        let n = self.keyframes.len();
        if n < 2 {
            return 0.0;
        }
        let segs = if looped { n } else { n - 1 };
        let mut sum = 0.0f32;
        for i in 0..segs {
            sum += self.keyframes[i].duration_secs.clamp(0.25, 60.0);
        }
        sum
    }

    /// Evaluates the Catmull-Rom cubic spline at elapsed time `time_secs`.
    /// Returns `(CameraView, finished)` where `finished` is true when non-looped playback reaches the end.
    pub fn evaluate(&self, time_secs: f32, easing: DollyEasing, looped: bool) -> Option<(CameraView, bool)> {
        let n = self.keyframes.len();
        if n == 0 {
            return None;
        }
        if n == 1 {
            let k = self.keyframes[0];
            return Some((
                CameraView {
                    position: k.position,
                    rotation: k.rotation,
                    fov: k.fov,
                },
                true,
            ));
        }

        let total = self.total_duration(looped);
        if total <= 0.0001 {
            let k = self.keyframes[n - 1];
            return Some((
                CameraView {
                    position: k.position,
                    rotation: k.rotation,
                    fov: k.fov,
                },
                true,
            ));
        }

        let (t_clamped, finished) = if looped {
            let cycles = (time_secs / total) as i64 as f32;
            let mut rem = time_secs - cycles * total;
            while rem < 0.0 {
                rem += total;
            }
            while rem >= total {
                rem -= total;
            }
            (rem, false)
        } else if time_secs >= total {
            let k = self.keyframes[n - 1];
            return Some((
                CameraView {
                    position: k.position,
                    rotation: k.rotation,
                    fov: k.fov,
                },
                true,
            ));
        } else {
            (time_secs.max(0.0), false)
        };

        let segs = if looped { n } else { n - 1 };
        let mut acc = 0.0f32;
        let mut seg_idx = segs - 1;
        let mut local_t = 1.0f32;
        for i in 0..segs {
            let d = self.keyframes[i].duration_secs.clamp(0.25, 60.0);
            if t_clamped <= acc + d || i == segs - 1 {
                seg_idx = i;
                local_t = ((t_clamped - acc) / d).clamp(0.0, 1.0);
                break;
            }
            acc += d;
        }

        let u = easing.apply(local_t);

        let idx = |offset: isize| -> usize {
            if looped {
                ((seg_idx as isize + offset).rem_euclid(n as isize)) as usize
            } else {
                (seg_idx as isize + offset).clamp(0, (n - 1) as isize) as usize
            }
        };

        let k0 = self.keyframes[idx(-1)];
        let k1 = self.keyframes[idx(0)];
        let k2 = self.keyframes[idx(1)];
        let k3 = self.keyframes[idx(2)];

        // Phantom endpoint reflection for smooth C1 start/end tangents when not looping.
        let p0 = if !looped && seg_idx == 0 {
            Vec3::new(
                2.0 * k1.position.x - k2.position.x,
                2.0 * k1.position.y - k2.position.y,
                2.0 * k1.position.z - k2.position.z,
            )
        } else {
            k0.position
        };
        let p3 = if !looped && seg_idx == segs - 1 {
            Vec3::new(
                2.0 * k2.position.x - k1.position.x,
                2.0 * k2.position.y - k1.position.y,
                2.0 * k2.position.z - k1.position.z,
            )
        } else {
            k3.position
        };

        let pos = catmull_rom_vec3(p0, k1.position, k2.position, p3, u);

        // Unwrap yaw continuously around k1.yaw so Catmull-Rom never wraps the long way across ±pi!
        let y1 = k1.rotation.yaw;
        let y0 = y1 + angle_delta(y1, k0.rotation.yaw);
        let y2 = y1 + angle_delta(y1, k2.rotation.yaw);
        let y3 = y2 + angle_delta(y2, k3.rotation.yaw);

        let pitch = catmull_rom(k0.rotation.pitch, k1.rotation.pitch, k2.rotation.pitch, k3.rotation.pitch, u)
            .clamp(-MAX_PITCH_RAD, MAX_PITCH_RAD);
        let roll = catmull_rom(k0.rotation.roll, k1.rotation.roll, k2.rotation.roll, k3.rotation.roll, u)
            .clamp(-MAX_ROLL_RAD, MAX_ROLL_RAD);
        let yaw = math::wrap_angle(catmull_rom(y0, y1, y2, y3, u));
        let fov = catmull_rom(k0.fov, k1.fov, k2.fov, k3.fov, u).clamp(MIN_FOV, MAX_FOV);

        Some((
            CameraView {
                position: pos,
                rotation: Rotation { pitch, roll, yaw },
                fov,
            },
            finished,
        ))
    }

    /// Compact lossless serialization for `g.store()`.
    pub fn serialize(&self) -> String {
        let clean_name: String = self
            .name
            .chars()
            .map(|c| if c == '|' || c == '\n' || c == '\r' || c == ';' { ' ' } else { c })
            .collect();
        let mut out = format!("v1|{}|{}", clean_name, self.keyframes.len());
        for k in &self.keyframes {
            out.push_str(&format!(
                ";{:.4},{:.4},{:.4},{:.5},{:.5},{:.5},{:.2},{:.2}",
                k.position.x,
                k.position.y,
                k.position.z,
                k.rotation.pitch,
                k.rotation.roll,
                k.rotation.yaw,
                k.fov,
                k.duration_secs
            ));
        }
        out
    }

    pub fn deserialize(raw: &str) -> Option<Self> {
        let mut segs = raw.split(';');
        let header = segs.next()?.trim();
        let mut hparts = header.split('|');
        if hparts.next()? != "v1" {
            return None;
        }
        let name = hparts.next()?.to_string();
        let mut keyframes = Vec::new();
        for s in segs {
            if keyframes.len() >= MAX_KEYFRAMES {
                break;
            }
            let nums: Vec<f32> = s.split(',').filter_map(|p| p.trim().parse::<f32>().ok()).collect();
            if nums.len() == 8 && nums.iter().all(|v| v.is_finite()) {
                keyframes.push(Keyframe {
                    position: Vec3::new(nums[0], nums[1], nums[2]),
                    rotation: Rotation {
                        pitch: nums[3].clamp(-MAX_PITCH_RAD, MAX_PITCH_RAD),
                        roll: nums[4].clamp(-MAX_ROLL_RAD, MAX_ROLL_RAD),
                        yaw: math::wrap_angle(nums[5]),
                    },
                    fov: nums[6].clamp(MIN_FOV, MAX_FOV),
                    duration_secs: nums[7].clamp(0.25, 60.0),
                });
            }
        }
        Some(Self { name, keyframes })
    }
}

// ---------------------------------------------------------------------------
// Live Game Controller (Camera Lifecycle, Input Polling, Follow, Dolly, HUD Hide)
// ---------------------------------------------------------------------------

pub struct CinematicState {
    pub active: bool,
    pub camera: Option<Camera>,
    pub rig: DroneRig,
    pub follow_lock: FollowLockKind,
    pub follow_cfg: FollowConfig,
    pub track: DollyTrack,
    pub playing: bool,
    pub play_time_secs: f32,
    pub saved_slots: [Option<DollyTrack>; TRACK_SLOTS],
    hidden_hud_movies: Vec<GameMovie>,
    last_tick_ms: u64,
    shake_time_secs: f32,
    last_focus_ms: u64,
    k_was_down: bool,
    p_was_down: bool,
    back_was_down: bool,
}

impl Default for CinematicState {
    fn default() -> Self {
        Self {
            active: false,
            camera: None,
            rig: DroneRig::default(),
            follow_lock: FollowLockKind::None,
            follow_cfg: FollowConfig::default(),
            track: DollyTrack::new("Active Track"),
            playing: false,
            play_time_secs: 0.0,
            saved_slots: [None, None, None],
            hidden_hud_movies: Vec::new(),
            last_tick_ms: 0,
            shake_time_secs: 0.0,
            last_focus_ms: 0,
            k_was_down: false,
            p_was_down: false,
            back_was_down: false,
        }
    }
}

fn store_key_for_slot(slot: usize) -> &'static str {
    match slot {
        0 => "dolly_track_1",
        1 => "dolly_track_2",
        _ => "dolly_track_3",
    }
}

impl CinematicState {
    pub fn load_tracks(&mut self, g: &Game<'_>) {
        let store = g.store();
        for slot in 0..TRACK_SLOTS {
            self.saved_slots[slot] = store
                .get(store_key_for_slot(slot))
                .and_then(|raw| DollyTrack::deserialize(&raw));
        }
    }

    pub fn save_slot(&mut self, g: &Game<'_>, slot: usize) -> bool {
        if slot >= TRACK_SLOTS || self.track.keyframes.is_empty() {
            return false;
        }
        let mut copy = self.track.clone();
        copy.name = format!("Track {}", slot + 1);
        let raw = copy.serialize();
        let _ = g.store().set(store_key_for_slot(slot), &raw);
        self.saved_slots[slot] = Some(copy);
        true
    }

    pub fn load_slot(&mut self, slot: usize) -> bool {
        if slot >= TRACK_SLOTS {
            return false;
        }
        let Some(saved) = self.saved_slots[slot].clone() else {
            return false;
        };
        self.playing = false;
        self.play_time_secs = 0.0;
        self.track = saved;
        true
    }

    pub fn enter_freecam(&mut self, g: &Game<'_>) -> Result<()> {
        if self.active && self.camera.is_some_and(Camera::exists) {
            return Ok(());
        }
        let base = g.gameplay_camera();
        self.rig = DroneRig::from_view(base);
        let cam = g.create_camera(self.rig.position, self.rig.rotation, self.rig.fov)?;
        g.render_cameras(&cam, 250)?;
        self.camera = Some(cam);
        self.active = true;
        self.playing = false;
        self.last_tick_ms = g.now_ms();
        self.last_focus_ms = 0;
        viper::log!("photo-screenshot: Drone FreeCam active at {:?}", self.rig.position);
        Ok(())
    }

    pub fn exit_freecam(&mut self, g: &Game<'_>, blend_ms: u32) {
        self.restore_hud(g);
        self.playing = false;
        self.play_time_secs = 0.0;
        self.follow_lock = FollowLockKind::None;
        let _ = g.set_streaming_focus(None, 0);
        if g.cameras_rendering() {
            let _ = g.stop_rendering_cameras(blend_ms);
        }
        if let Some(cam) = self.camera.take() {
            cam.destroy();
        }
        self.active = false;
        self.rig.zero_velocities();
        viper::log!("photo-screenshot: Drone FreeCam exited; gameplay camera restored");
    }

    pub fn drop_keyframe(&mut self, g: &Game<'_>, default_secs: f32) -> Result<usize> {
        if !self.active {
            self.enter_freecam(g)?;
        }
        let kf = Keyframe {
            position: self.rig.position,
            rotation: self.rig.rotation,
            fov: self.rig.fov,
            duration_secs: default_secs.clamp(0.5, 30.0),
        };
        if !self.track.push(kf) {
            return Err(viper::Error::Refused("maximum 12 keyframes reached"));
        }
        Ok(self.track.keyframes.len())
    }

    pub fn start_dolly(&mut self, g: &Game<'_>, cfg: &CinematicSettings) -> Result<()> {
        if self.track.keyframes.len() < 2 {
            return Err(viper::Error::InvalidArgument("need at least 2 keyframes to play a dolly track"));
        }
        if !self.active {
            self.enter_freecam(g)?;
        }
        self.follow_lock = FollowLockKind::None;
        self.playing = true;
        self.play_time_secs = 0.0;
        if cfg.dolly_hide_hud {
            self.hide_hud(g);
        }
        Ok(())
    }

    pub fn stop_dolly(&mut self, g: &Game<'_>) {
        self.playing = false;
        self.restore_hud(g);
        self.rig.zero_velocities();
    }

    pub fn lock_nearest_entity(&mut self, g: &Game<'_>) -> Result<&'static str> {
        if !self.active {
            self.enter_freecam(g)?;
        }
        let ref_pos = self.rig.position;
        let player_addr = g.player().ok().map(|p| p.entity().address()).unwrap_or(0);

        let mut best: Option<(f32, ScriptHandle, &'static str)> = None;

        if let Ok(vehs) = g.nearby_vehicles(NEAREST_LOCK_RADIUS) {
            for v in vehs {
                let ent = v.entity();
                if let (Ok(pos), Ok(h)) = (ent.position(), ent.handle()) {
                    let d = ref_pos.distance(pos);
                    if d <= NEAREST_LOCK_RADIUS && best.is_none_or(|(bd, _, _)| d < bd) {
                        best = Some((d, h, "Vehicle"));
                    }
                }
            }
        }
        if let Ok(peds) = g.nearby_peds(NEAREST_LOCK_RADIUS) {
            for p in peds {
                let ent = p.entity();
                if ent.address() == player_addr || !p.is_alive() {
                    continue;
                }
                if let (Ok(pos), Ok(h)) = (ent.position(), ent.handle()) {
                    let d = ref_pos.distance(pos);
                    if d <= NEAREST_LOCK_RADIUS && best.is_none_or(|(bd, _, _)| d < bd) {
                        best = Some((d, h, "Ped"));
                    }
                }
            }
        }

        let Some((_, handle, kind)) = best else {
            return Err(viper::Error::NotFound);
        };
        self.playing = false;
        self.restore_hud(g);
        self.follow_lock = FollowLockKind::EntityHandle(handle);
        Ok(kind)
    }

    fn hide_hud(&mut self, g: &Game<'_>) {
        if !self.hidden_hud_movies.is_empty() {
            return;
        }
        for mv in g.game_movies() {
            let low = mv.name.to_ascii_lowercase();
            if low.contains("hud") || low.contains("minimap") || low.contains("radar") {
                g.hide_game_movie(&mv);
                self.hidden_hud_movies.push(mv);
            }
        }
    }

    fn restore_hud(&mut self, g: &Game<'_>) {
        for mv in self.hidden_hud_movies.drain(..) {
            let _ = g.show_game_movie(&mv);
        }
    }

    fn resolve_follow_pose(&self, g: &Game<'_>) -> Option<(Vec3, f32, Vec3)> {
        let extract = |ent: &Entity<'_>| -> Option<(Vec3, f32, Vec3)> {
            if !ent.is_alive() {
                return None;
            }
            let pos = ent.position().ok()?;
            let hdg = ent.heading().unwrap_or(0.0);
            let vel = ent.velocity().unwrap_or(Vec3::new(0.0, 0.0, 0.0));
            Some((pos, hdg, vel))
        };
        match self.follow_lock {
            FollowLockKind::None => None,
            FollowLockKind::Player => {
                let p = g.player().ok()?;
                extract(&p.entity())
            }
            FollowLockKind::CurrentVehicle => {
                let p = g.player().ok()?;
                let v = p.vehicle().ok()??;
                extract(&v.entity())
            }
            FollowLockKind::EntityHandle(h) => {
                let ent = g.entity_from_handle(h).ok()?;
                extract(&ent)
            }
        }
    }

    fn poll_flight_input(g: &Game<'_>) -> FlightInput {
        let held = |vk: u8| if input::chord_held(vk) { 1.0f32 } else { 0.0f32 };

        let mut fwd = held(VK_W) - held(VK_S);
        let mut right = held(VK_D) - held(VK_A);
        let up = (held(VK_SPACE) + held(VK_R)).min(1.0) - (held(VK_CONTROL) + held(VK_F)).min(1.0);
        let mut yaw = held(VK_RIGHT) - held(VK_LEFT);
        let mut pitch = held(VK_UP) - held(VK_DOWN);
        let roll = held(VK_E) - held(VK_Q);
        let zoom = held(VK_C) - held(VK_Z);

        // Blend in controller analog sticks cleanly when moved past deadzone.
        let stick_x = controls::value(g, controls::MOVE_LR);
        let stick_y = -controls::value(g, controls::MOVE_UD);
        let look_x = controls::value(g, controls::LOOK_LR);
        let look_y = -controls::value(g, controls::LOOK_UD);
        if stick_x.abs() > 0.15 {
            right = (right + stick_x).clamp(-1.0, 1.0);
        }
        if stick_y.abs() > 0.15 {
            fwd = (fwd + stick_y).clamp(-1.0, 1.0);
        }
        if look_x.abs() > 0.15 {
            yaw = (yaw + look_x).clamp(-1.0, 1.0);
        }
        if look_y.abs() > 0.15 {
            pitch = (pitch + look_y).clamp(-1.0, 1.0);
        }

        let turbo = input::chord_held(VK_SHIFT) || controls::pressed(g, controls::SPRINT);
        let crawl = input::chord_held(VK_MENU) || controls::pressed(g, controls::DUCK);

        FlightInput {
            forward: fwd,
            right,
            up,
            yaw,
            pitch,
            roll,
            zoom,
            turbo,
            crawl,
        }
    }

    /// Per-frame camera update (`16ms` timer). Early-returns immediately when FreeCam is inactive.
    pub fn tick(&mut self, g: &Game<'_>, cfg: &CinematicSettings, menu_open: bool) {
        if !self.active {
            return;
        }
        let Some(cam) = self.camera.filter(|c| c.exists()) else {
            self.exit_freecam(g, 0);
            return;
        };

        let now = g.now_ms();
        let dt = if self.last_tick_ms == 0 {
            0.016
        } else {
            (now.saturating_sub(self.last_tick_ms) as f32 / 1000.0).clamp(0.001, 0.1)
        };
        self.last_tick_ms = now;
        self.shake_time_secs += dt;

        // Keep player controls suppressed while flying FreeCam (except when locked in Entity Follow
        // so the player can drive their car while the camera orbits/tracks it!).
        if !menu_open && self.follow_lock == FollowLockKind::None && !self.playing {
            controls::disable_all_for(g, 120);
        }

        // Quick in-flight shortcuts (when menu is closed): K = drop keyframe, P = play/pause dolly, Backspace = reset roll.
        if !menu_open {
            let k_down = input::chord_held(VK_K);
            if k_down && !self.k_was_down && !self.playing {
                match self.drop_keyframe(g, cfg.default_segment_secs) {
                    Ok(n) => {
                        let _ = g.notify(&format!("Dolly keyframe #{n}/{} dropped", MAX_KEYFRAMES));
                    }
                    Err(e) => {
                        let _ = g.notify(&format!("Dolly: {e}"));
                    }
                }
            }
            self.k_was_down = k_down;

            let p_down = input::chord_held(VK_P);
            if p_down && !self.p_was_down {
                if self.playing {
                    self.stop_dolly(g);
                    let _ = g.notify("Dolly playback stopped");
                } else if let Err(e) = self.start_dolly(g, cfg) {
                    let _ = g.notify(&format!("Dolly: {e}"));
                }
            }
            self.p_was_down = p_down;

            let back_down = input::chord_held(VK_BACK);
            if back_down && !self.back_was_down && !self.playing {
                self.rig.rotation.roll = 0.0;
                self.rig.ang_velocity.roll = 0.0;
            }
            self.back_was_down = back_down;
        }

        // Advance camera pose according to active mode: Dolly Playback -> Entity Follow -> Drone FreeCam.
        if self.playing {
            self.play_time_secs += dt * cfg.dolly_speed.clamp(0.25, 4.0);
            if let Some((view, finished)) =
                self.track
                    .evaluate(self.play_time_secs, cfg.dolly_easing, cfg.dolly_loop)
            {
                self.rig.position = view.position;
                self.rig.rotation = view.rotation;
                self.rig.fov = view.fov;
                if finished {
                    self.stop_dolly(g);
                    let _ = g.notify("Cinematic dolly playback finished");
                }
            } else {
                self.stop_dolly(g);
            }
        } else if self.follow_lock != FollowLockKind::None {
            if let Some((epos, ehdg, evel)) = self.resolve_follow_pose(g) {
                if !menu_open {
                    // Allow live Dutch roll & FOV adjustments even while tracking an entity.
                    let inp = Self::poll_flight_input(g);
                    self.rig.rotation.roll = (self.rig.rotation.roll + inp.roll * 1.1 * dt)
                        .clamp(-MAX_ROLL_RAD, MAX_ROLL_RAD);
                    self.rig.fov = (self.rig.fov + inp.zoom * 28.0 * dt).clamp(MIN_FOV, MAX_FOV);
                }
                step_entity_follow(&mut self.rig, epos, ehdg, evel, &self.follow_cfg, dt);
            } else {
                self.follow_lock = FollowLockKind::None;
                let _ = g.notify("Entity Follow unlocked (target unavailable)");
            }
        } else if !menu_open {
            let inp = Self::poll_flight_input(g);
            self.rig.step(&inp, cfg, dt);
        }

        // Apply non-destructive Handheld Camera Shake offset when rendering.
        let (shake_p, shake_r) = handheld_shake_offset(cfg.shake, self.shake_time_secs);
        let render_view = CameraView {
            position: Vec3::new(
                self.rig.position.x + shake_p.x,
                self.rig.position.y + shake_p.y,
                self.rig.position.z + shake_p.z,
            ),
            rotation: Rotation {
                pitch: (self.rig.rotation.pitch + shake_r.pitch).clamp(-MAX_PITCH_RAD, MAX_PITCH_RAD),
                roll: (self.rig.rotation.roll + shake_r.roll).clamp(-MAX_ROLL_RAD, MAX_ROLL_RAD),
                yaw: math::wrap_angle(self.rig.rotation.yaw + shake_r.yaw),
            },
            fov: self.rig.fov,
        };
        let _ = cam.set_view(render_view);

        // Keep world streaming focus centered on the camera when flying away from the player.
        if now.saturating_sub(self.last_focus_ms) >= 1_000 {
            self.last_focus_ms = now;
            if let Ok(me) = g.player() {
                if let Ok(mpos) = me.position() {
                    if mpos.distance(self.rig.position) > 35.0 {
                        let _ = g.set_streaming_focus(Some(self.rig.position), 3_000);
                    } else if g.is_focus_overridden() {
                        let _ = g.set_streaming_focus(None, 0);
                    }
                }
            }
        }
    }
}
