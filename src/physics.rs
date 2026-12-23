//! FooBillard's ball physics, ported from `billmove.c`.
//!
//! Copyright (C) 2001 Florian Berger
//! Copyright (C) 2010 - 2013 Holger Schaekel
//! Rust port (C) 2026 David and the Asciiverse contributors
//! GNU General Public License version 2.
//!
//! Units are metres, kilograms and seconds. The table lies in the x-y plane,
//! long side along y, and z = 0 is the height of a resting ball's centre.
//! What was global in the C (the move log) belongs to a `World` here, so a
//! shot can be tried out on a copy.

use crate::vec::{EZ, Vec3, ZERO, rot_ax, v};

pub const BALL_M: f64 = 0.17;
pub const BALL_D: f64 = 57.15e-3;
/// One step of the simulation.
pub const TIMESTEP: f64 = 0.01;
const GRAVITY: f64 = 9.81;
const MU_ROLL: f64 = 0.03;
const MU_SLIDE: f64 = 0.2;
const MU_BALL: f64 = 0.1;
const SPOT_R: f64 = 12.0e-3;
const SLIDE_THRESH: f64 = 1.0e-2;
const OMEGA_MIN: f64 = SLIDE_THRESH / SPOT_R;
/// "never" as a square root in the collision times
const SQRTM1: f64 = 100000.0;
/// Collisions one step may hold before the rest wait for the next (the C has
/// room for 1000 in a whole shot and no check).
const MAX_DEPTH: usize = 400;

#[derive(Clone, Debug)]
pub struct Ball {
    /// number painted on it; 0 is the white
    pub nr: usize,
    pub r: Vec3,
    pub v: Vec3,
    /// spin, rad/s around the axis it points along
    pub w: Vec3,
    /// the ball's own axes in table coordinates, for drawing it rolling
    pub b: [Vec3; 3],
    pub in_game: bool,
    /// falling into this pocket (still in the game until it is gone)
    pub in_hole: Option<usize>,
}

impl Ball {
    /// Moment of inertia, 2/5 m r^2.
    const I: f64 = BALL_M * BALL_D * BALL_D / 10.0;

    pub fn new(nr: usize, r: Vec3) -> Ball {
        Ball { nr, r, v: ZERO, w: ZERO, b: [v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0), EZ], in_game: true, in_hole: None }
    }

    pub fn stop_at(&mut self, r: Vec3) {
        self.r = r;
        self.v = ZERO;
        self.w = ZERO;
        self.in_game = true;
        self.in_hole = None;
    }

    /// Speed of the ball's skin at the point facing `normal`'s far side.
    fn rim_speed(&self, normal: Vec3) -> Vec3 {
        self.w.cross(normal.scale(-BALL_D / 2.0))
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Shape {
    /// a triangle with its normal
    Tri([Vec3; 3], Vec3),
    /// an edge between two points
    Edge(Vec3, Vec3),
}

#[derive(Clone, Copy, Debug)]
pub struct Border {
    pub shape: Shape,
    pub mu: f64,
    pub loss0: f64,
    pub loss_max: f64,
    pub loss_wspeed: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Hole {
    pub pos: Vec3,
    /// where the computer player aims
    pub aim: Vec3,
    pub r: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// ball `ball` met a cushion or the cloth
    Wall { ball: usize, pos: Vec3, v: Vec3 },
    Balls { a: usize, b: usize, pos: [Vec3; 2], v: [Vec3; 2] },
    Out { ball: usize },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Logged {
    pub event: Event,
    pub step: u32,
    pub time: f64,
}

/// What happened since the shot was played: all the rules look at.
#[derive(Clone, Debug, Default)]
pub struct MoveLog {
    pub events: Vec<Logged>,
    pub step: u32,
}

impl MoveLog {
    pub fn clear(&mut self) {
        self.events.clear();
        self.step = 0;
    }
    fn iter(&self) -> impl Iterator<Item = Event> + '_ {
        self.events.iter().map(|l| l.event)
    }
    /// Balls out, in the order they went.
    pub fn outs(&self) -> impl Iterator<Item = usize> + '_ {
        self.iter().filter_map(|e| if let Event::Out { ball } = e { Some(ball) } else { None })
    }
    pub fn out(&self, nr: usize) -> bool {
        self.outs().any(|b| b == nr)
    }
    pub fn out_full(&self) -> usize {
        self.outs().filter(|b| (1..8).contains(b)).count()
    }
    pub fn out_half(&self) -> usize {
        self.outs().filter(|&b| b > 8).count()
    }
    /// The first ball struck, and where it lay.
    pub fn first_hit(&self) -> Option<(usize, Vec3)> {
        self.iter().find_map(|e| match e {
            Event::Balls { a, b, pos, .. } => Some(if a != 0 { (a, pos[0]) } else { (b, pos[1]) }),
            _ => None,
        })
    }
    /// The balls that ball `nr` touched, in order.
    pub fn hits_of(&self, nr: usize) -> impl Iterator<Item = usize> + '_ {
        self.iter().filter_map(move |e| match e {
            Event::Balls { a, b, .. } if a == nr => Some(b),
            Event::Balls { a, b, .. } if b == nr => Some(a),
            _ => None,
        })
    }
    /// Did a ball meet a cushion outside `inside` before the first ball was hit?
    pub fn wall_before_hit(&self, inside: impl Fn(Vec3) -> bool) -> bool {
        self.iter()
            .take_while(|e| !matches!(e, Event::Balls { .. }))
            .any(|e| matches!(e, Event::Wall { pos, .. } if !inside(pos)))
    }
    /// Events of the newest step, for the sounds.
    pub fn last_step(&self) -> impl Iterator<Item = &Logged> + '_ {
        self.events.iter().rev().take_while(|l| l.step == self.step)
    }
}

#[derive(Clone, Debug)]
pub struct World {
    pub balls: Vec<Ball>,
    pub borders: Vec<Border>,
    pub holes: Vec<Hole>,
    /// table length between the cushions; the width is half of it
    pub length: f64,
    pub log: MoveLog,
    /// Stop balls that FooBillard leaves creeping: its spin friction ends
    /// just below `OMEGA_MIN`, but a ball only rests when its whole spin is
    /// below that, so one turning on the spot can crawl on at 1 mm/s for an
    /// hour. Off only to compare with the C.
    pub settle: bool,
    /// clock inside one step
    logtime: f64,
}

impl World {
    pub fn new(balls: Vec<Ball>, borders: Vec<Border>, holes: Vec<Hole>, length: f64) -> World {
        World { balls, borders, holes, length, log: MoveLog::default(), settle: true, logtime: 0.0 }
    }

    pub fn ball(&self, nr: usize) -> &Ball {
        self.balls.iter().find(|b| b.nr == nr).expect("ball number")
    }

    pub fn ball_mut(&mut self, nr: usize) -> &mut Ball {
        self.balls.iter_mut().find(|b| b.nr == nr).expect("ball number")
    }

    fn record(&mut self, event: Event, time: f64) {
        self.log.events.push(Logged { event, step: self.log.step, time });
    }

    /// Which pocket a ball is over.
    fn hole_at(&self, r: Vec3) -> Option<usize> {
        self.holes.iter().position(|h| (h.pos - r).abs() < h.r)
    }

    /// One time step. True while anything still moves.
    pub fn step(&mut self, dt: f64) -> bool {
        self.log.step += 1;
        self.euler(dt, 0);
        let mut moving = false;
        for i in 0..self.balls.len() {
            if !self.balls[i].in_game {
                continue;
            }
            if self.balls[i].v.abs() != 0.0 || self.balls[i].w.abs() != 0.0 {
                moving = true;
            }
            if self.balls[i].r.z <= 0.0 {
                friction(&mut self.balls[i], dt, self.settle);
            }
            let over = self.hole_at(self.balls[i].r).is_some();
            let b = &mut self.balls[i];
            // gravity for a ball in the air
            if b.r.z.abs() < 0.001 && b.r.z.abs() > 0.00001 && b.v.z < 0.4 && !over {
                b.r.z = 0.0;
                b.v.z = 0.0;
            }
            if b.r.z != 0.0 && b.v.z != 0.0 {
                b.v.z += -GRAVITY * dt;
            }
            // air resistance
            let speed = b.v.abs();
            if speed != 0.0 {
                let dv = speed * 0.001;
                b.v = b.v - b.v.scale(dv / speed);
            }
        }
        self.remove_fallen();
        for i in 0..self.balls.len() {
            if let Some(h) = self.hole_at(self.balls[i].r) {
                self.balls[i].in_hole = Some(h);
            }
            let Some(h) = self.balls[i].in_hole else { continue };
            let hole = self.holes[h];
            let b = &mut self.balls[i];
            b.v.z -= GRAVITY * dt;
            let mut dr = b.r - hole.pos;
            dr.z = 0.0;
            if dr.abs() > hole.r {
                // rattle against the inside of the pocket
                b.v = b.v - b.v.proj(dr).scale(2.0);
                let z = b.r.z;
                b.r = hole.pos + dr.unit().scale(hole.r);
                b.r.z = z;
            }
        }
        moving
    }

    fn remove_fallen(&mut self) {
        for i in 0..self.balls.len() {
            let r = self.balls[i].r;
            if r.z < -0.1 || r.x.abs() > self.length / 2.0 / 1.2 || r.y.abs() > self.length / 1.525 {
                let b = &mut self.balls[i];
                b.stop_at(ZERO);
                b.in_game = false;
                let ball = b.nr;
                self.record(Event::Out { ball }, 0.0);
            }
        }
    }

    fn drift(&mut self, dt: f64) {
        for b in &mut self.balls {
            b.r = b.r + b.v.scale(dt);
            let dphi = b.w.abs() * dt;
            if dphi > 1.0e-30 {
                rot_ax(b.w, &mut b.b, dphi);
            }
        }
    }

    /// Move everything by `dt`; at the earliest collision inside it, go back
    /// there, let the two act on each other and carry on with the rest.
    fn euler(&mut self, dt: f64, depth: usize) {
        if depth == 0 {
            self.logtime = dt;
        } else {
            self.logtime += dt;
        }
        self.drift(dt);
        if depth > MAX_DEPTH {
            log::warn!("more than {MAX_DEPTH} collisions in one step");
            return;
        }
        enum Hit {
            Wall(usize, usize),
            Ball(usize, usize),
        }
        let mut dtmin = 0.0;
        let mut hit = None;
        for (i, b) in self.balls.iter().enumerate().filter(|(_, b)| b.in_game) {
            for (j, w) in self.borders.iter().enumerate() {
                let t = wall_time(b, w);
                if t < dtmin && t > -dt && !wall_parting(b, w, -dt) {
                    dtmin = t;
                    hit = Some(Hit::Wall(i, j));
                }
            }
            for (j, o) in self.balls.iter().enumerate().filter(|&(j, o)| j != i && o.in_game) {
                let t = ball_time(b, o);
                if t < dtmin && t > -dt && !balls_parting(o, b, -dt) {
                    dtmin = t;
                    hit = Some(Hit::Ball(j, i));
                }
            }
        }
        let Some(hit) = hit else { return };
        let time = self.logtime + dtmin;
        match hit {
            Hit::Wall(i, j) => {
                let b = &self.balls[i];
                self.record(Event::Wall { ball: b.nr, pos: b.r, v: b.v }, time);
                self.logtime += dtmin;
                self.drift(dtmin);
                hit_wall(&mut self.balls[i], &self.borders[j]);
            }
            Hit::Ball(j, i) => {
                let (a, b) = (&self.balls[j], &self.balls[i]);
                self.record(Event::Balls { a: a.nr, b: b.nr, pos: [a.r, b.r], v: [a.v, b.v] }, time);
                self.logtime += dtmin;
                self.drift(dtmin);
                let mut a = self.balls[j].clone();
                hit_ball(&mut a, &mut self.balls[i]);
                self.balls[j] = a;
            }
        }
        self.euler(-dtmin, depth + 1);
    }
}

/// Sliding and rolling on the cloth.
fn friction(b: &mut Ball, dt: f64, settle: bool) {
    let down = v(0.0, 0.0, -BALL_D / 2.0);
    let up = v(0.0, 0.0, BALL_D / 2.0);
    let slip = b.w.cross(down) + b.v;
    if slip.abs() > SLIDE_THRESH {
        let accel = ZERO + slip.unit().scale(-MU_SLIDE * GRAVITY);
        let moment = accel.cross(down).scale(BALL_M);
        let waccel = moment.scale(-1.0 / Ball::I);
        b.w = b.w + waccel.scale(dt);
        b.v = b.v + accel.scale(dt);
        let slip2 = b.w.cross(down) + b.v;
        let d = slip - slip2;
        let (p1, p2) = (slip.dot(d), slip2.dot(d));
        if ZERO.line_dist(slip, slip2) <= SLIDE_THRESH && ((p1 > 0.0 && p2 < 0.0) || (p2 > 0.0 && p1 < 0.0)) {
            // the slip went through zero: it rolls from here
            b.v = b.w.cross(up);
        }
    } else {
        let mut moment = ZERO;
        if EZ.dot(b.w).abs() > OMEGA_MIN {
            moment = moment + v(0.0, 0.0, b.w.z).unit().scale(MU_SLIDE * BALL_M * GRAVITY * SPOT_R);
        }
        let roll = v(0.0, 0.0, BALL_M * GRAVITY * MU_ROLL * Ball::I / BALL_M / BALL_D).cross(b.v.unit());
        let waccel = (moment + roll).scale(-1.0 / Ball::I);
        b.w = b.w + waccel.scale(dt);
        b.v = b.w.cross(up);
        if settle && b.w.z.abs() <= OMEGA_MIN && b.v.abs() < SLIDE_THRESH {
            b.v = ZERO;
            b.w = ZERO;
        }
    }
    if b.w.abs() < OMEGA_MIN && b.v.abs() < SLIDE_THRESH {
        b.v = ZERO;
        b.w = ZERO;
    }
}

fn in_range(r: Vec3, s: &Shape) -> bool {
    match *s {
        Shape::Tri([r1, r2, r3], _) => {
            let (d1, d2, d3) = (r2 - r1, r3 - r2, r1 - r3);
            let n = d1.cross(d2).unit();
            let side = |p: Vec3, d: Vec3| (r - p).dot(n.cross(d).unit()) >= 0.0;
            side(r1, d1) && side(r2, d2) && side(r3, d3)
        }
        Shape::Edge(r1, r2) => {
            let dr = r2 - r1;
            let len = dr.abs();
            let d = (r - r1).dot(dr) / len;
            d >= 0.0 && d < len
        }
    }
}

/// The earlier root of t^2 + 2pt + q: when two things touch.
fn meet_time(p: f64, q: f64) -> f64 {
    let s = if p * p > q { (p * p - q).sqrt() } else { SQRTM1 };
    let (t1, t2) = (-p + s, -p - s);
    if t1 < t2 { t1 } else { t2 }
}

fn wall_time(b: &Ball, w: &Border) -> f64 {
    if !in_range(b.r, &w.shape) {
        return 1e20;
    }
    match w.shape {
        Shape::Tri([r1, ..], n) => {
            let h = (b.r - r1).dot(n) - BALL_D / 2.0;
            -h / b.v.dot(n)
        }
        Shape::Edge(r1, r2) => {
            let dr = r2 - r1;
            let r = (b.r - r1).ncomp(dr);
            let v = b.v.ncomp(dr);
            let vs = v.abs_sq();
            let p = v.dot(r) / vs;
            let q = (r.abs_sq() - BALL_D * BALL_D / 4.0) / vs;
            // unlike meet_time, a miss is "far in the future" for both roots
            if p * p > q { meet_time(p, q) } else { SQRTM1 }
        }
    }
}

fn ball_time(a: &Ball, b: &Ball) -> f64 {
    let (dv, dr) = (a.v - b.v, a.r - b.r);
    let vs = dv.abs_sq();
    let mut ds = (BALL_D + BALL_D) / 2.0;
    ds *= ds;
    meet_time(dv.dot(dr) / vs, (dr.abs_sq() - ds) / vs)
}

fn wall_parting(b: &Ball, w: &Border, dt: f64) -> bool {
    match w.shape {
        Shape::Tri(_, n) => b.v.dot(n) > 0.0,
        Shape::Edge(r1, r2) => b.v.dot((b.r + b.v.scale(dt) - r1).ncomp(r2 - r1)) > 0.0,
    }
}

fn balls_parting(a: &Ball, b: &Ball, dt: f64) -> bool {
    ((b.r + b.v.scale(dt)) - (a.r + a.v.scale(dt))).dot(b.v - a.v) > 0.0
}

fn hit_wall(b: &mut Ball, w: &Border) {
    let n = match w.shape {
        Shape::Tri(_, n) => n,
        Shape::Edge(r1, r2) => (b.r - r1).ncomp(r2 - r1).unit(),
    };
    let vn = b.v.proj(n);
    let vp = b.v - vn;
    // across the cushion
    let loss = w.loss0 + (w.loss_max - w.loss0) * (1.0 - (-vn.abs() / w.loss_wspeed).exp());
    let mut dv = vn.scale(-(1.0 + (1.0 - loss).sqrt()));
    b.v = b.v + dv;
    // along it, by friction
    dv = (b.rim_speed(n) + vp).unit().scale(-dv.abs() * w.mu);
    let mut dw = dv.scale(BALL_M / 2.0 / Ball::I).cross(n.scale(BALL_D));
    let dw2 = dw + b.w.proj(dw);
    if dw2.dot(b.w) < 0.0 {
        dw = dw - dw2;
        dv = dv.unit().scale(dw.abs() * 2.0 * Ball::I / BALL_M / BALL_D);
    }
    b.w = b.w + dw;
    b.v = b.v + dv;
}

fn hit_ball(b1: &mut Ball, b2: &mut Ball) {
    let n = (b1.r - b2.r).unit();
    // in the first ball's frame; equal masses swap the normal part
    let rel = b2.v - b1.v;
    let dvn = n.scale(n.dot(rel));
    let dvp = rel - dvn;
    b2.v = b1.v + dvp;
    b1.v = b1.v + dvn;
    // spin rubs off
    let dpn = dvn.scale(BALL_M);
    let rim1 = b1.w.cross(n.scale(-BALL_D / 2.0));
    let rim2 = b2.w.cross(n.scale(BALL_D / 2.0));
    let dir = ((rim2 - rim1) + dvp).unit();
    let mut dpp = dir.scale(-dpn.abs() * MU_BALL);
    let mut dw2 = dpp.cross(n).scale(BALL_D / Ball::I);
    let mut dw1 = dpp.cross(n).scale(BALL_D / Ball::I);
    let max2 = (b2.w - b1.w).proj(dw2).scale(0.5);
    let max1 = (b1.w - b2.w).proj(dw2).scale(0.5);
    if dw1.abs() > max1.abs() || dw2.abs() > max2.abs() {
        dpp = dpp.scale(max2.abs() / dw2.abs());
        dw2 = max2;
        dw1 = max1;
    }
    b1.w = b1.w - dw1;
    b2.w = b2.w - dw2;
    let mut dv1 = dpp.scale(-BALL_M);
    let mut dv2 = dpp.scale(BALL_M);
    dv1.z = 0.0;
    dv2.z = 0.0;
    b1.v = b1.v + dv1;
    b2.v = b2.v + dv2;
}
