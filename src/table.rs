//! Tables and racks, ported from FooBillard's `billard.c`.
//!
//! Copyright (C) 2001 Florian Berger
//! Copyright (C) 2010 - 2013 Holger Schaekel
//! Rust port (C) 2026 David and the Asciiverse contributors
//! GNU General Public License version 2.

use crate::physics::{BALL_D, Ball, Border, Hole, Shape, World};
use crate::rng::Rng;
use crate::vec::{Vec3, ZERO, v};
use std::f64::consts::{PI, SQRT_2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Eight,
    Nine,
    Carom,
    Snooker,
}

pub const KINDS: [Kind; 4] = [Kind::Eight, Kind::Nine, Kind::Carom, Kind::Snooker];

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Eight => "8-ball",
            Kind::Nine => "9-ball",
            Kind::Carom => "Carom",
            Kind::Snooker => "Snooker",
        }
    }
    pub fn parse(s: &str) -> Option<Kind> {
        match s.to_ascii_lowercase().as_str() {
            "8" | "8ball" | "8-ball" => Some(Kind::Eight),
            "9" | "9ball" | "9-ball" => Some(Kind::Nine),
            "carom" | "carambole" => Some(Kind::Carom),
            "snooker" => Some(Kind::Snooker),
            _ => None,
        }
    }
    pub fn pockets(self) -> bool {
        self != Kind::Carom
    }
}

/// Playing lengths, by the foot size tables are sold by.
pub const SIZES: [(&str, f64); 4] = [
    ("7 ft", 7.0 * 2.54 * 12.0 / 100.0),
    ("8 ft", 8.0 * 2.54 * 12.0 / 100.0),
    ("9 ft", 9.0 * 2.54 * 12.0 / 100.0),
    ("12 ft", 11.708 * 2.54 * 12.0 / 100.0),
];

pub const HOLE1_R: f64 = 0.110 / 2.0;
pub const HOLE2_R: f64 = 0.115 / 2.0;
pub const CUSHION_D: f64 = 0.035;
pub const HOLE1_TAN: f64 = 1.42815;
pub const HOLE2_TAN: f64 = 0.36397;
pub const HOLE2_OFFS: f64 = HOLE2_R + 0.005;
const AIM_OFFS: f64 = 0.02;

/// Mouth of a corner pocket, and of a middle one.
pub fn hole1_w() -> f64 {
    2.0 * HOLE1_R - SQRT_2 * CUSHION_D * (1.0 - HOLE1_TAN)
}
pub fn hole2_w() -> f64 {
    HOLE2_R * 2.0 + HOLE2_TAN * CUSHION_D * 2.0
}
pub fn hole1_offs() -> f64 {
    0.04 / SQRT_2
}

/// Scale of the snooker markings against a full-size table.
fn snooker_scale(l: f64) -> f64 {
    l / 3.571042
}
pub fn baulk(l: f64) -> f64 {
    -l / 2.0 + snooker_scale(l) * 0.737
}
pub fn d_radius(l: f64) -> f64 {
    snooker_scale(l) * 0.292
}

fn cushion(shape: Shape, mu: f64) -> Border {
    Border { shape, mu, loss0: 0.2, loss_max: 0.5, loss_wspeed: 4.0 }
}

/// The cloth, as two triangles a hair below the balls.
fn cloth(w2: f64, l2: f64, loss_max: f64, loss_wspeed: f64) -> [Border; 2] {
    let z = -BALL_D / 2.0 - 0.0001;
    let up = v(0.0, 0.0, 1.0);
    [[v(-w2, -l2, z), v(w2, -l2, z), v(w2, l2, z)], [v(-w2, -l2, z), v(-w2, l2, z), v(w2, l2, z)]]
        .map(|t| Border { shape: Shape::Tri(t, up), mu: 0.2, loss0: 0.6, loss_max, loss_wspeed })
}

fn pocket_table(l: f64) -> (Vec<Border>, Vec<Hole>) {
    let (w2, l2) = (l / 2.0 / 2.0, l / 2.0);
    let r = BALL_D / 2.0;
    let h1 = hole1_w() / SQRT_2;
    let h2 = hole2_w() / 2.0;
    let mut out = Vec::new();
    // the six cushions
    for (a, b, n) in [
        ((w2, l2 - h1), (w2, h2), (-1.0, 0.0)),
        ((w2, -l2 + h1), (w2, -h2), (-1.0, 0.0)),
        ((-w2, l2 - h1), (-w2, h2), (1.0, 0.0)),
        ((-w2, -l2 + h1), (-w2, -h2), (1.0, 0.0)),
        ((-w2 + h1, l2), (w2 - h1, l2), (0.0, -1.0)),
        ((-w2 + h1, -l2), (w2 - h1, -l2), (0.0, 1.0)),
    ] {
        let t = [v(a.0, a.1, -r), v(b.0, b.1, 0.0), v(a.0, a.1, r)];
        out.push(cushion(Shape::Tri(t, v(n.0, n.1, 0.0)), 0.1));
    }
    // the twelve corners at the pockets, and the jaws behind them:
    // corner, direction of the jaw, which way round its normal goes
    let posts = [
        ((w2, l2 - h1), (1.0, HOLE1_TAN), false),
        ((w2 - h1, l2), (HOLE1_TAN, 1.0), true),
        ((-w2, l2 - h1), (-1.0, HOLE1_TAN), true),
        ((-w2 + h1, l2), (-HOLE1_TAN, 1.0), false),
        ((w2, -l2 + h1), (1.0, -HOLE1_TAN), true),
        ((w2 - h1, -l2), (HOLE1_TAN, -1.0), false),
        ((-w2, -l2 + h1), (-1.0, -HOLE1_TAN), false),
        ((-w2 + h1, -l2), (-HOLE1_TAN, -1.0), true),
        ((-w2, h2), (-1.0, -HOLE2_TAN), false),
        ((-w2, -h2), (-1.0, HOLE2_TAN), true),
        ((w2, h2), (1.0, -HOLE2_TAN), true),
        ((w2, -h2), (1.0, HOLE2_TAN), false),
    ];
    for ((x, y), _, _) in posts {
        out.push(cushion(Shape::Edge(v(x, y, -r), v(x, y, r)), 0.1));
    }
    for ((x, y), (dx, dy), flip) in posts {
        let (r1, r2, r3) = (v(x, y, -r), v(x, y, r), v(x + dx, y + dy, 0.0));
        let up = if flip { r1 - r2 } else { r2 - r1 };
        out.push(cushion(Shape::Tri([r1, r2, r3], up.cross(r3 - r1).unit()), 0.1));
    }
    out.extend(cloth(w2, l2, 0.99, 1.5));
    let o1 = hole1_offs();
    let mut holes: Vec<Hole> = [1.0, -1.0]
        .map(|s| Hole { pos: v(s * (w2 + HOLE2_OFFS), 0.0, 0.0), aim: v(s * (w2 - AIM_OFFS), 0.0, 0.0), r: HOLE2_R })
        .into();
    // FooBillard aims at the lower left pocket from outside the table (a
    // sign slip: y is -l2 - 0.02 there, inside for the other five); fixed
    holes.extend([(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].map(|(sx, sy)| Hole {
        pos: v(sx * (w2 + o1), sy * (l2 + o1), 0.0),
        aim: v(sx * (w2 - AIM_OFFS), sy * (l2 - AIM_OFFS), 0.0),
        r: HOLE1_R,
    }));
    (out, holes)
}

fn carom_table(l: f64) -> Vec<Border> {
    let (w2, l2) = (l / 2.0 / 2.0, l / 2.0);
    let z = 0.14 * BALL_D;
    let mut out: Vec<Border> = [
        ((w2, l2), (w2, -l2)),
        ((-w2, -l2), (-w2, l2)),
        ((-w2, l2), (w2, l2)),
        ((-w2, -l2), (w2, -l2)),
    ]
    .map(|(a, b)| cushion(Shape::Edge(v(a.0, a.1, z), v(b.0, b.1, z)), 0.12))
    .into();
    out.extend(cloth(w2, l2, 0.9, 2.0));
    out
}

/// A fresh table with the balls racked.
pub fn world(kind: Kind, l: f64, rng: &mut Rng) -> World {
    let (borders, holes) = if kind.pockets() { pocket_table(l) } else { (carom_table(l), Vec::new()) };
    let mut w = World::new(Vec::new(), borders, holes, l);
    w.balls = match kind {
        Kind::Eight => eight(l, rng),
        Kind::Nine => nine(l, rng),
        Kind::Carom => vec![
            Ball::new(0, v(l / 2.0 / 4.0, -l / 4.0, 0.0)),
            Ball::new(1, v(0.0, -l / 4.0, 0.0)),
            Ball::new(2, v(0.0, l / 4.0, 0.0)),
        ],
        Kind::Snooker => snooker(l, rng),
    };
    for b in &mut w.balls {
        let mut any = || v(rng.unit() - 0.5, rng.unit() - 0.5, rng.unit() - 0.5);
        let x = any().unit();
        let y = any().ncomp(x).unit();
        b.b = [x, y, x.cross(y)];
    }
    w
}

fn jitter(r: Vec3, size: f64, rng: &mut Rng) -> Vec3 {
    let a = rng.unit() * 2.0 * PI;
    r + v(a.cos(), a.sin(), 0.0).scale(size)
}

/// Positions of a triangle, row by row from the front ball, left to right.
fn triangle(front: Vec3, rows: usize, gap: f64) -> Vec<Vec3> {
    let (back, side) = (v(-0.5, 0.5 * 3f64.sqrt(), 0.0).scale(gap), v(1.0, 0.0, 0.0).scale(gap));
    (0..rows)
        .flat_map(|row| (0..=row).map(move |i| front + back.scale(row as f64) + side.scale(i as f64)))
        .collect()
}

fn eight(l: f64, rng: &mut Rng) -> Vec<Ball> {
    const POSERR: f64 = 0.007;
    // the 8 in the middle of the third row, the rest shuffled
    let mut nrs: Vec<usize> = (1..16).filter(|&n| n != 8).collect();
    for i in (1..nrs.len()).rev() {
        nrs.swap(i, rng.below(i + 1));
    }
    nrs.insert(4, 8);
    let mut out = vec![Ball::new(0, v(0.0, -l / 4.0, 0.0))];
    for (nr, r) in nrs.into_iter().zip(triangle(v(0.0, l / 4.0, 0.0), 5, (1.0 + 2.0 * POSERR) * BALL_D)) {
        out.push(Ball::new(nr, jitter(r, POSERR * 0.95 * BALL_D, rng)));
    }
    out
}

fn nine(l: f64, rng: &mut Rng) -> Vec<Ball> {
    // steps up-left and up-right from the 1: a diamond with the 9 inside
    let spots = [(0, 0), (0, 2), (2, 2), (2, 0), (1, 0), (0, 1), (1, 2), (2, 1), (1, 1)];
    let a = v(-0.5 * 1.01, 0.5 * 3f64.sqrt() * 1.01, 0.0).scale(BALL_D);
    let b = v(0.5 * 1.01, 0.5 * 3f64.sqrt() * 1.01, 0.0).scale(BALL_D);
    let mut out = vec![Ball::new(0, v(0.0, -l / 4.0, 0.0))];
    for (i, (m, n)) in spots.into_iter().enumerate() {
        let r = v(0.0, l / 4.0, 0.0) + a.scale(m as f64) + b.scale(n as f64);
        let size = rng.unit() * 0.0049 * BALL_D;
        out.push(Ball::new(i + 1, jitter(r, size, rng)));
    }
    out
}

/// Reds are 1 and 8 to 21; yellow 2, green 3, brown 4, blue 5, pink 6, black 7.
fn snooker(l: f64, rng: &mut Rng) -> Vec<Ball> {
    let reds = triangle(v(0.0, l / 4.0 + 1.1 * BALL_D, 0.0), 5, 1.01 * BALL_D);
    let mut out: Vec<Ball> = (0..22).map(|nr| Ball::new(nr, snooker_spots(l)[nr.min(7)])).collect();
    for (nr, r) in std::iter::once(1).chain(8..22).zip(reds) {
        out[nr].r = r;
    }
    for b in &mut out[1..] {
        let size = rng.unit() * 0.0049 * BALL_D;
        b.r = jitter(b.r, size, rng);
    }
    out
}

/// White, (no spot for red), yellow, green, brown, blue, pink, black.
pub fn snooker_spots(l: f64) -> [Vec3; 8] {
    let (y, x) = (baulk(l), d_radius(l));
    [
        v(0.1, y, 0.0),
        ZERO,
        v(x, y, 0.0),
        v(-x, y, 0.0),
        v(0.0, y, 0.0),
        ZERO,
        v(0.0, l / 4.0, 0.0),
        v(0.0, l / 2.0 - snooker_scale(l) * 0.324, 0.0),
    ]
}

/// Put a snooker ball back on its spot, or the highest free one.
pub fn spot_snooker(w: &mut World, nr: usize) {
    let spots = snooker_spots(w.length);
    w.ball_mut(nr).in_game = false;
    let free = |w: &World, p: Vec3| !w.balls.iter().any(|b| b.in_game && (p - b.r).abs() < BALL_D + 0.001);
    let mut at = spots[nr];
    if !free(w, at) {
        match (2..=7).rev().find(|&i| free(w, spots[i])) {
            Some(i) => at = spots[i],
            None => {
                while !free(w, at) {
                    at.y -= 0.001;
                }
            }
        }
    }
    w.ball_mut(nr).stop_at(at);
}

pub fn on_table(l: f64, p: Vec3) -> bool {
    p.x.abs() <= (l / 2.0 - BALL_D) / 2.0 && p.y.abs() <= (l - BALL_D) / 2.0
}

/// Where the cue ball may go when it is in hand.
pub fn in_hand_area(kind: Kind, l: f64, p: Vec3) -> bool {
    match kind {
        Kind::Eight | Kind::Nine => on_table(l, p) && p.y <= -l / 4.0,
        Kind::Carom => true,
        Kind::Snooker => {
            let y = baulk(l);
            p.y <= y && (p - v(0.0, y, 0.0)).abs() <= d_radius(l)
        }
    }
}

pub fn overlaps(w: &World, nr: usize, p: Vec3) -> bool {
    w.balls.iter().any(|b| b.nr != nr && b.in_game && (p - b.r).abs() < BALL_D)
}

/// After a shot no two balls may share a place: each looks for the nearest
/// free one in a widening spiral.
pub fn part_balls(w: &mut World) {
    for i in 0..w.balls.len() {
        if !w.balls[i].in_game {
            continue;
        }
        let (nr, at) = (w.balls[i].nr, w.balls[i].r);
        let mut phi: f64 = 0.0;
        loop {
            let r = (phi / 2.0 / PI).floor() * 0.01;
            let p = v(at.x + r * phi.cos(), at.y + r * phi.sin(), 0.0);
            if on_table(w.length, p) && !overlaps(w, nr, p) {
                w.balls[i].r.x = p.x;
                w.balls[i].r.y = p.y;
                break;
            }
            phi += 0.01;
        }
    }
}
