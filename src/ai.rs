//! The computer player, ported from FooBillard's `aiplayer.c`: it looks for
//! the straightest pot on the table and plays it, with an error that depends
//! on how good it is.
//!
//! Copyright (C) 2001 Florian Berger
//! Copyright (C) 2010 - 2013 Holger Schaekel
//! Rust port (C) 2026 David and the Asciiverse contributors
//! GNU General Public License version 2.
//!
//! One change: with no pot on in 8-ball and 9-ball, FooBillard takes a ball
//! by a count that includes balls already gone and may run off the list.
//! Here those games use what its snooker player does, the first legal ball
//! that can be reached, full or thin.

use crate::physics::{BALL_D, Hole, World};
use crate::rng::Rng;
use crate::rules::Match;
use crate::table::Kind;
use crate::vec::{Vec3, ZERO, v};
use std::f64::consts::PI;

/// How hard the computer hits, always.
pub const STRENGTH: f64 = 0.7;

/// Something in the way of ball `i` (by index) going to `aim`?
fn blocked(w: &World, i: usize, aim: Vec3) -> bool {
    let from = w.balls[i].r;
    let way = aim - from;
    let (len, u) = (way.abs(), way.unit());
    w.balls.iter().enumerate().any(|(j, b)| {
        let d = b.r - from;
        let along = u.dot(d);
        j != i && b.in_game && along > 0.0 && along < len && u.cross(d).abs() < BALL_D
    })
}

/// Where the cue ball has to be when it hits `ball` to send it to `aim`.
fn contact(ball: Vec3, aim: Vec3) -> Vec3 {
    ball + (ball - aim).unit().scale(BALL_D)
}

/// Direction to shoot in, and whether it is a try at a pot (or carom).
pub fn aim(w: &World, m: &Match, err: f64, rng: &mut Rng) -> (Vec3, bool) {
    let cue = w.balls.iter().position(|b| b.nr == m.player().cue).expect("cue ball");
    let found = match m.kind {
        Kind::Eight | Kind::Nine => pot(w, m, cue),
        Kind::Snooker => snooker_pot(w, m, cue),
        Kind::Carom => carom(w, cue),
    };
    let way = found.or_else(|| reach(w, m, cue)).unwrap_or_else(|| {
        let legal: Vec<Vec3> = w.balls.iter().filter(|b| m.wanted(w, b.nr)).map(|b| b.r).collect();
        if legal.is_empty() { v(0.0, 1.0, 0.0) } else { legal[rng.below(legal.len())] - w.balls[cue].r }
    });
    let mut off = || rng.unit() - 0.5;
    let miss = if m.kind == Kind::Carom { ZERO } else { v(off(), off(), 0.0).scale(0.02 * err) };
    ((way + miss).unit(), found.is_some())
}

/// The straightest clear pot of a legal ball.
fn pot(w: &World, m: &Match, cue: usize) -> Option<Vec3> {
    let from = w.balls[cue].r;
    let mut best: Option<(f64, Vec3)> = None;
    for (i, b) in w.balls.iter().enumerate() {
        if !m.wanted(w, b.nr) {
            continue;
        }
        for h in &w.holes {
            let hit = contact(b.r, h.aim);
            if blocked(w, cue, hit) || blocked(w, i, h.aim) {
                continue;
            }
            let angle = (hit - from).angle(h.aim - hit).abs();
            if angle < best.map_or(PI, |b| b.0) {
                best = Some((angle, hit - from));
            }
        }
    }
    best.map(|b| b.1)
}

/// Snooker weighs the angle, the way into the pocket, both distances and
/// what the ball is worth.
fn snooker_pot(w: &World, m: &Match, cue: usize) -> Option<Vec3> {
    let from = w.balls[cue].r;
    let mut best = (12.0, None);
    for i in (1..w.balls.len()).rev().filter(|&i| m.wanted(w, w.balls[i].nr)) {
        let r = w.balls[i].r;
        for (j, h) in w.holes.iter().enumerate() {
            let middle = j <= 1;
            let aim = snooker_aim(h, middle);
            let hit = contact(r, aim);
            if blocked(w, cue, hit) || blocked(w, i, aim) {
                continue;
            }
            let angle = (hit - from).angle(aim - hit).abs();
            let into = (aim - r).angle(v(2.0 * aim.x, aim.y, 0.0) - aim);
            let jaws = if middle { 0.64 * into.powf(3.0) } else { 5.0 * (into - PI / 4.0).abs().powf(3.0) };
            let weight = 0.64 * angle.powf(3.0)
                + jaws
                + 0.04 * 0.7 * (r - aim).abs_sq()
                + 0.15 * 0.2 * (r - from).abs()
                - 1.5 * 0.3 * (i as f64 - 2.0);
            if weight < best.0 {
                best = (weight, Some(hit - from));
            }
        }
    }
    best.1
}

fn snooker_aim(h: &Hole, middle: bool) -> Vec3 {
    if middle {
        h.aim.scale(1.02)
    } else {
        v(h.aim.x - 0.007 * h.aim.x.signum(), h.aim.y - 0.007 * h.aim.y.signum(), h.aim.z)
    }
}

/// A legal ball the cue ball can get to, if only thinly.
fn reach(w: &World, m: &Match, cue: usize) -> Option<Vec3> {
    let from = w.balls[cue].r;
    for i in (0..w.balls.len()).rev().filter(|&i| m.wanted(w, w.balls[i].nr)) {
        let to = w.balls[i].r;
        let across = (to - from).turn_z(PI / 2.0).unit();
        let mut d = -(BALL_D - 0.001);
        while d < BALL_D - 0.001 {
            let way = to + across.scale(d) - from;
            let way = way - way.unit().scale(BALL_D / 1.99);
            if !blocked(w, cue, from + way) {
                return Some(way);
            }
            d += 0.005;
        }
    }
    None
}

/// Carom: touch one ball so that the cue ball goes on to the other.
fn carom(w: &World, cue: usize) -> Option<Vec3> {
    let from = w.balls[cue].r;
    let mut best: Option<(f64, Vec3)> = None;
    for i in (0..3).filter(|&i| i != cue) {
        let j = 3 - cue - i;
        let (one, two) = (w.balls[i].r, w.balls[j].r);
        let d = two - one;
        let th = (BALL_D / d.abs()).acos();
        for turn in [th, -th] {
            let p = d.turn_z(turn).unit().scale(BALL_D);
            let first = one + p - from;
            let second = two - (one + p);
            if first.dot(second) > 0.0 && first.dot(p) < 0.0 {
                let a = first.angle(second);
                if a < best.map_or(PI, |b| b.0) {
                    best = Some((a, first));
                }
            }
        }
    }
    best.map(|b| b.1)
}
