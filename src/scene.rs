//! What the table looks like: a small ray caster. The scene is simple
//! enough to ask exactly what each ray meets: balls, a cue, the rail, the
//! cloth, a pocket or the floor. Both views, from above and down the cue,
//! are the same scene through different cameras.

use crate::physics::BALL_D;
use crate::table::{self, CUSHION_D, HOLE1_R, HOLE1_TAN, HOLE2_OFFS, HOLE2_R, HOLE2_TAN, Kind};
use crate::vec::{Vec3, v};

pub type Rgb = [f32; 3];

const R: f64 = BALL_D / 2.0;
/// Height of the rail over the middle of the balls.
const RAIL_H: f64 = 0.012;
/// Rail from the cushion's nose to the table's edge.
pub const FRAME: f64 = 0.135;
pub const CUE_LEN: f64 = 1.4;
const IVORY: Rgb = [0.95, 0.92, 0.82];
const FELT: Rgb = [0.05, 0.40, 0.30];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub nr: usize,
    pub r: Vec3,
    pub b: [Vec3; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cue {
    /// tip, and direction from the tip to the butt
    pub tip: Vec3,
    pub dir: Vec3,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub kind: Kind,
    pub length: f64,
    pub balls: Vec<Piece>,
    pub cue: Option<Cue>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    Solid(Rgb),
    Stripe(Rgb),
    Plain(Rgb),
}

pub fn paint(kind: Kind, nr: usize) -> Paint {
    const YELLOW: Rgb = [0.98, 0.78, 0.08];
    const BLUE: Rgb = [0.10, 0.25, 0.85];
    const RED: Rgb = [0.86, 0.09, 0.08];
    const BLACK: Rgb = [0.07, 0.07, 0.08];
    const PURPLE: Rgb = [0.45, 0.16, 0.66];
    const ORANGE: Rgb = [1.0, 0.45, 0.05];
    const GREEN: Rgb = [0.12, 0.70, 0.18];
    const MAROON: Rgb = [0.48, 0.10, 0.10];
    const POOL: [Rgb; 8] = [YELLOW, BLUE, RED, PURPLE, ORANGE, GREEN, MAROON, BLACK];
    match (kind, nr) {
        (_, 0) => Paint::Plain(IVORY),
        (Kind::Carom, 1) => Paint::Plain(YELLOW),
        (Kind::Carom, _) => Paint::Plain(RED),
        (Kind::Snooker, 2) => Paint::Plain(YELLOW),
        (Kind::Snooker, 3) => Paint::Plain(GREEN),
        (Kind::Snooker, 4) => Paint::Plain([0.50, 0.27, 0.10]),
        (Kind::Snooker, 5) => Paint::Plain(BLUE),
        (Kind::Snooker, 6) => Paint::Plain([1.0, 0.50, 0.65]),
        (Kind::Snooker, 7) => Paint::Plain(BLACK),
        (Kind::Snooker, _) => Paint::Plain(RED),
        (_, n) if n > 8 => Paint::Stripe(POOL[n - 9]),
        (_, n) => Paint::Solid(POOL[n - 1]),
    }
}

/// Part of the table a point (seen from above) belongs to.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Zone {
    Cloth,
    Pocket,
    Cushion,
    Wood,
    Outside,
}

fn mul(c: Rgb, k: f32) -> Rgb {
    c.map(|x| x * k)
}
fn mix(a: Rgb, b: Rgb, k: f32) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)
}

impl Scene {
    fn half(&self) -> (f64, f64) {
        (self.length / 4.0, self.length / 2.0)
    }

    fn zone(&self, p: Vec3) -> Zone {
        let (w2, l2) = self.half();
        // everything is the same in the four corners
        let (x, y) = (p.x.abs(), p.y.abs());
        let (ox, oy) = (x - w2, y - l2);
        if ox < 0.0 && oy < 0.0 {
            return Zone::Cloth;
        }
        if ox > FRAME || oy > FRAME {
            return Zone::Outside;
        }
        if self.kind.pockets() {
            let off = table::hole1_offs();
            let mouth = table::hole1_w() / std::f64::consts::SQRT_2;
            let corner = (ox - off).hypot(oy - off) < HOLE1_R
                || (ox < off && oy < off && (ox < 0.0 || y > l2 - mouth + ox * HOLE1_TAN) && (oy < 0.0 || x > w2 - mouth + oy * HOLE1_TAN));
            let middle = (ox - HOLE2_OFFS).hypot(y) < HOLE2_R || ((0.0..HOLE2_OFFS).contains(&ox) && y < table::hole2_w() / 2.0 - ox * HOLE2_TAN);
            if corner || middle {
                return Zone::Pocket;
            }
        }
        if ox < CUSHION_D && oy < CUSHION_D { Zone::Cushion } else { Zone::Wood }
    }

    /// Nearest ball a ray meets.
    fn ball(&self, o: Vec3, d: Vec3) -> Option<(f64, &Piece)> {
        let mut best: Option<(f64, &Piece)> = None;
        for b in &self.balls {
            let to = b.r - o;
            let along = to.dot(d);
            let off = to.abs_sq() - along * along;
            if along > 0.0 && off < R * R {
                let t = along - (R * R - off).sqrt();
                if best.is_none_or(|x| t < x.0) {
                    best = Some((t, b));
                }
            }
        }
        best
    }

    /// Is a point on the cloth's height hidden by a ball?
    pub fn hidden(&self, eye: Vec3, d: Vec3, far: f64) -> bool {
        self.ball(eye, d).is_some_and(|(t, _)| t < far)
    }

    /// Where a ray meets the cue, a cone: distance, place along
    /// it (0 at the tip) and how squarely it is hit.
    fn cue(&self, o: Vec3, d: Vec3) -> Option<(f64, f64, f64)> {
        let c = self.cue?;
        let n = d.cross(c.dir);
        let nn = n.abs_sq();
        if nn < 1e-9 {
            return None;
        }
        // nearest approach of the two lines
        let w = c.tip - o;
        let t = w.cross(c.dir).dot(n) / nn;
        let s = w.cross(d).dot(n) / nn;
        if t <= 0.0 || !(0.0..CUE_LEN).contains(&s) {
            return None;
        }
        let gap = (w.dot(n) / nn.sqrt()).abs();
        let r = 0.0065 + 0.009 * s / CUE_LEN;
        (gap < r).then(|| (t - r, s, (1.0 - gap / r * (gap / r)).sqrt()))
    }

    /// Color seen along a ray. `soft` is the size of a sample on the table,
    /// so thin lines do not vanish between samples.
    pub fn trace(&self, o: Vec3, d: Vec3, soft: f64) -> Rgb {
        let ball = self.ball(o, d);
        let cue = self.cue(o, d);
        let near = ball.map_or(f64::MAX, |b| b.0);
        if let Some((_, s, square)) = cue.filter(|c| c.0 < near) {
            return cue_color(s, square as f32);
        }
        let mut far = f64::MAX;
        let mut color = [0.012, 0.013, 0.02];
        if d.z < -1e-6 {
            let at = |z: f64| {
                let t = (z - o.z) / d.z;
                (t, o + d.scale(t))
            };
            let (t, p) = at(RAIL_H);
            (far, color) = match self.zone(p) {
                Zone::Cushion => (t, self.lit(p, mul(FELT, if self.nose(p) < 0.008 + soft * 0.5 { 1.55 } else { 1.2 }))),
                Zone::Wood => (t, self.wood(p, soft)),
                over => {
                    let (t, p) = at(-R);
                    match (over, self.zone(p)) {
                        (Zone::Outside, Zone::Outside) => {
                            let (t, p) = at(-0.84);
                            let k = 1.0 / (1.0 + 0.5 * (p.x * p.x + p.y * p.y));
                            let plank = if (p.x * 7.0).rem_euclid(1.0) < 0.06 { 0.6 } else { 1.0 };
                            (t, mul([0.11, 0.075, 0.055], (k * plank) as f32))
                        }
                        (Zone::Outside, _) => (t, [0.16, 0.075, 0.03]),
                        (_, Zone::Cloth) => (t, self.cloth(p, soft)),
                        (Zone::Pocket, _) | (_, Zone::Pocket) => (t + 0.12, [0.01, 0.01, 0.012]),
                        // the side of the cushion, under its nose
                        _ => (t, self.lit(p, mul(FELT, 0.55))),
                    }
                }
            };
        }
        match ball {
            Some((t, b)) if t < far => self.ball_color(b, o + d.scale(t), d),
            _ => color,
        }
    }

    /// Distance behind the cushion's nose.
    fn nose(&self, p: Vec3) -> f64 {
        let (w2, l2) = self.half();
        (p.x.abs() - w2).max(p.y.abs() - l2)
    }

    /// One wide lamp over the table.
    fn lit(&self, p: Vec3, c: Rgb) -> Rgb {
        let (w2, l2) = self.half();
        let (x, y) = (p.x / w2, p.y / l2);
        mul(c, (1.18 - 0.16 * x * x - 0.22 * y * y) as f32)
    }

    fn cloth(&self, p: Vec3, soft: f64) -> Rgb {
        let mut c = self.lit(p, FELT);
        let line = (soft * 0.5).max(0.003);
        let l = self.length;
        let marked = match self.kind {
            Kind::Eight | Kind::Nine => (p.y + l / 4.0).abs() < line || p.x.hypot(p.y - l / 4.0) < 0.008 + line * 0.5,
            Kind::Carom => false,
            Kind::Snooker => {
                let (y, r) = (table::baulk(l), table::d_radius(l));
                (p.y - y).abs() < line || (p.y < y && (p.x.hypot(p.y - y) - r).abs() < line)
            }
        };
        if marked {
            c = mix(c, [0.75, 0.85, 0.75], 0.32);
        }
        // shadows, a little to the lower right of each ball
        let mut light = 1.0f64;
        for b in self.balls.iter().filter(|b| b.r.z > -R) {
            let up = b.r.z.max(0.0) * 0.6;
            let q = (p.x - b.r.x - R * 0.38 - up).hypot(p.y - b.r.y - R * 0.38 - up) / R;
            if q < 1.35 {
                light = light.min(0.30 + 0.70 * ((q - 0.75) / 0.6).clamp(0.0, 1.0));
            }
        }
        if let Some(cue) = self.cue {
            let q = p - (cue.tip + v(0.012, 0.012, 0.0));
            let flat = v(cue.dir.x, cue.dir.y, 0.0);
            let along = q.dot(flat.unit());
            if along > 0.0 && along < CUE_LEN * flat.abs() && v(q.x, q.y, 0.0).ncomp(flat).abs() < 0.010 {
                light = light.min(0.6);
            }
        }
        mul(c, light as f32)
    }

    fn wood(&self, p: Vec3, soft: f64) -> Rgb {
        let (w2, l2) = self.half();
        let side = p.x.abs() - w2 > p.y.abs() - l2;
        let (along, across) = if side { (p.y, p.x) } else { (p.x, p.y) };
        // sights, at the eighths of the length
        let step = l2 / 4.0;
        let k = (along / step).round();
        let gap = (along - k * step).hypot(self.nose(p) - 0.075);
        if gap < 0.006 + soft * 0.4 && !(side && k == 0.0 && self.kind.pockets()) && k.abs() < if side { 4.0 } else { 2.0 } {
            return [0.85, 0.80, 0.62];
        }
        let grain = (across * 260.0 + (along * 9.0).sin() * 2.0).sin() * 0.07 + (along * 31.0 + across * 90.0).sin() * 0.04;
        let edge = if self.nose(p) > FRAME - 0.012 { 0.65 } else { 1.0 };
        self.lit(p, mul([0.42, 0.20, 0.085], ((1.0 + grain) * edge) as f32))
    }

    fn ball_color(&self, b: &Piece, p: Vec3, d: Vec3) -> Rgb {
        let n = (p - b.r).scale(1.0 / R);
        let own = v(n.dot(b.b[0]), n.dot(b.b[1]), n.dot(b.b[2]));
        let base = match paint(self.kind, b.nr) {
            Paint::Plain(c) => c,
            Paint::Solid(_) if own.x.abs() > 0.90 => IVORY,
            Paint::Solid(c) => c,
            Paint::Stripe(c) if own.z.abs() < 0.52 && own.x.abs() < 0.90 => c,
            Paint::Stripe(_) => IVORY,
        };
        let lamp = v(-0.34, -0.34, 0.88);
        let front = n.dot(lamp).max(0.0);
        // light thrown back by the cloth from below
        let bounce = mul(FELT, 0.35 * (-n.z).max(0.0) as f32);
        let mirror = d - n.scale(2.0 * d.dot(n));
        let shine = mirror.dot(lamp).max(0.0).powi(36) as f32;
        let k = (0.34 + 0.78 * front) as f32;
        let sunk = if b.r.z < 0.0 { (1.0 + b.r.z / 0.1).max(0.0) as f32 } else { 1.0 };
        std::array::from_fn(|i| (base[i] * k + bounce[i] + shine * 0.85) * sunk)
    }
}

fn cue_color(s: f64, square: f32) -> Rgb {
    let c = match s {
        s if s < 0.012 => [0.25, 0.45, 0.75],
        s if s < 0.035 => [0.95, 0.93, 0.85],
        s if s < 0.80 => [0.86, 0.66, 0.38],
        s if (0.80..0.83).contains(&s) => [0.9, 0.85, 0.7],
        _ => [0.30, 0.09, 0.06],
    };
    mul(c, 0.45 + 0.65 * square)
}
