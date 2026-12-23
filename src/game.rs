//! A game at the table: whose turn it is, placing, aiming, the stroke and
//! the balls running. The stroke is FooBillard's (`queue_shot`,
//! `billard3d.c`; Florian Berger, Holger Schaekel, GPL-2.0).

use crate::ai;
use crate::audio::{Audio, Sound};
use crate::physics::{BALL_D, Event, TIMESTEP, World};
use crate::rng::Rng;
use crate::rules::Match;
use crate::table::{self, Kind};
use crate::vec::{EZ, Vec3, v};
use std::f64::consts::PI;

const MAX_SPEED: f64 = 7.0;
/// Table time runs at three quarters of the clock, as in FooBillard.
const PACE: f64 = 0.75;
/// The cue's least slope, in degrees above the table.
pub const FLAT: f64 = 3.0;
pub const STEEP: f64 = 70.0;
/// Farthest from the middle the tip may strike.
pub const MAX_SPIN: f64 = (BALL_D - 0.010) / 2.0;
const STROKE: f64 = 0.45;

/// How good the computer is: FooBillard's players run from 0.0 (never
/// misses) to 1.9, with 0.3 its own default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Easy,
    Normal,
    Hard,
}

pub const LEVELS: [Level; 3] = [Level::Easy, Level::Normal, Level::Hard];

impl Level {
    pub fn name(self) -> &'static str {
        ["Easy", "Normal", "Hard"][self as usize]
    }
    pub fn err(self) -> f64 {
        [1.1, 0.3, 0.02][self as usize]
    }
    pub fn parse(s: &str) -> Option<Level> {
        LEVELS.into_iter().find(|l| l.name().eq_ignore_ascii_case(s))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    /// cue ball in hand
    Place,
    Aim,
    /// the computer turns its cue from one angle to another
    Think { t: f64, from: f64, to: f64 },
    /// the cue on its way
    Stroke { t: f64 },
    Rolling,
    Over,
}

pub struct Game {
    pub world: World,
    pub m: Match,
    pub cpu: [Option<Level>; 2],
    pub phase: Phase,
    /// direction of the shot, clockwise from the far end of the table
    pub angle: f64,
    pub power: f64,
    /// where the tip strikes, right and up from the ball's middle
    pub spin: (f64, f64),
    /// slope of the cue, degrees
    pub slope: f64,
    pub message: String,
    pub foul: bool,
    pub fast: bool,
    pub shots: u32,
    /// seconds since the phase began
    pub since: f64,
    /// the human's power, kept while the computer plays
    kept_power: f64,
    rest: f64,
    pub rng: Rng,
}

impl Game {
    pub fn new(kind: Kind, length: f64, cpu: [Option<Level>; 2], seed: u64) -> Game {
        let mut rng = Rng::new(seed);
        let world = table::world(kind, length, &mut rng);
        let names = match cpu {
            [None, Some(_)] => ["You", "Computer"],
            [None, None] => ["Player 1", "Player 2"],
            [Some(_), None] => ["Computer", "You"],
            _ => ["Computer 1", "Computer 2"],
        };
        let mut g = Game {
            world,
            m: Match::new(kind, names.map(String::from)),
            cpu,
            phase: Phase::Aim,
            angle: 0.0,
            power: 0.7,
            spin: (0.0, 0.0),
            slope: FLAT,
            message: String::new(),
            foul: false,
            fast: false,
            shots: 0,
            since: 0.0,
            kept_power: 0.7,
            rest: 0.0,
            rng,
        };
        log::info!("new game {kind:?}, table {length:.3} m, computer {cpu:?}, seed {seed}");
        g.begin_turn();
        g
    }

    pub fn cue_nr(&self) -> usize {
        self.m.player().cue
    }
    pub fn cue_pos(&self) -> Vec3 {
        self.world.ball(self.cue_nr()).r
    }
    pub fn human(&self) -> bool {
        self.cpu[self.m.turn].is_none()
    }
    pub fn can_aim(&self) -> bool {
        self.phase == Phase::Aim && self.human()
    }
    pub fn dir(&self) -> Vec3 {
        v(self.angle.sin(), self.angle.cos(), 0.0)
    }

    fn enter(&mut self, p: Phase) {
        log::info!("phase {p:?}");
        self.phase = p;
        self.since = 0.0;
    }

    fn begin_turn(&mut self) {
        self.spin = (0.0, 0.0);
        self.slope = FLAT;
        if self.m.over() {
            self.enter(Phase::Over);
            return;
        }
        if let Some(level) = self.cpu[self.m.turn] {
            let (d, sure) = ai::aim(&self.world, &self.m, level.err(), &mut self.rng);
            let to = d.x.atan2(d.y);
            log::info!("computer aims at {:.2} degrees, pot in sight: {sure}", to.to_degrees());
            self.power = ai::STRENGTH;
            // the short way round
            let from = to - wrap(to - self.angle);
            self.enter(Phase::Think { t: 0.0, from, to });
            return;
        }
        self.power = self.kept_power;
        // look at the nearest ball that may be played
        let cue = self.cue_pos();
        let near = self.world.balls.iter().filter(|b| self.m.wanted(&self.world, b.nr)).map(|b| b.r - cue);
        if let Some(d) = near.min_by(|a, b| a.abs().total_cmp(&b.abs())) {
            self.angle = d.x.atan2(d.y);
        }
        self.enter(if self.m.player().in_hand { Phase::Place } else { Phase::Aim });
    }

    pub fn turn_cue(&mut self, by: f64) {
        if self.can_aim() {
            self.angle = wrap(self.angle + by);
        }
    }
    pub fn aim_at(&mut self, p: Vec3) {
        let d = p - self.cue_pos();
        if self.can_aim() && d.abs() > BALL_D / 2.0 {
            self.angle = d.x.atan2(d.y);
        }
    }
    pub fn add_power(&mut self, by: f64) {
        self.set_power(self.power + by);
    }
    pub fn set_power(&mut self, to: f64) {
        if self.human() && matches!(self.phase, Phase::Aim | Phase::Place) {
            self.power = to.clamp(0.02, 1.0);
        }
    }
    pub fn add_spin(&mut self, right: f64, up: f64) {
        if self.can_aim() {
            let (x, y) = (self.spin.0 + right, self.spin.1 + up);
            let k = (MAX_SPIN / x.hypot(y).max(1e-9)).min(1.0);
            self.spin = (x * k, y * k);
        }
    }
    pub fn add_slope(&mut self, by: f64) {
        if self.can_aim() {
            self.slope = (self.slope + by).clamp(FLAT, STEEP);
        }
    }

    /// Move the cue ball in hand; false where it may not lie.
    pub fn place(&mut self, p: Vec3) -> bool {
        let (kind, l) = (self.m.kind, self.world.length);
        let ok = self.phase == Phase::Place && self.human() && table::in_hand_area(kind, l, p) && !table::overlaps(&self.world, 0, p);
        if ok {
            self.world.ball_mut(0).r = p;
        }
        ok
    }

    /// Pick the cue ball up again, while it is still in hand.
    pub fn pick_up(&mut self) {
        if self.can_aim() && self.m.player().in_hand {
            self.enter(Phase::Place);
        }
    }

    /// The computer's advice: aim as it would, without missing.
    pub fn hint(&mut self) {
        if self.can_aim() {
            let (d, sure) = ai::aim(&self.world, &self.m, 0.0, &mut self.rng);
            self.angle = d.x.atan2(d.y);
            self.message = if sure { "The computer would play this one." } else { "Nothing easy: this one at least hits a ball you may play." }.into();
        }
    }

    /// Space: put the cue ball down, play the shot.
    pub fn act(&mut self) {
        match self.phase {
            Phase::Place if self.human() => self.enter(Phase::Aim),
            Phase::Aim if self.human() => {
                self.kept_power = self.power;
                self.enter(Phase::Stroke { t: 0.0 });
            }
            _ => {}
        }
    }

    /// Velocity and spin the stroke gives the cue ball.
    fn stroke(&self) -> (Vec3, Vec3) {
        let x = -(90.0 - self.slope) * PI / 180.0;
        // points back along the cue
        let dir = v(self.angle.sin() * x.sin(), self.angle.cos() * x.sin(), x.cos());
        let nx = EZ.cross(dir).unit();
        let ny = nx.cross(dir).unit();
        let hit = nx.scale(self.spin.0) + ny.scale(-self.spin.1);
        (dir.scale(-MAX_SPEED * self.power), dir.cross(hit).scale(2.0 * 3.0 * MAX_SPEED * self.power / BALL_D / BALL_D))
    }

    fn shoot(&mut self, audio: &Audio) {
        let (vel, w) = self.stroke();
        let nr = self.cue_nr();
        log::info!(
            "shot {} by {}: angle {:.2}, power {:.2}, spin {:?}, slope {}",
            self.shots + 1,
            self.m.player().name,
            self.angle.to_degrees(),
            self.power,
            self.spin,
            self.slope
        );
        self.world.log.clear();
        let b = self.world.ball_mut(nr);
        b.v = vel;
        b.w = w;
        self.shots += 1;
        self.message.clear();
        self.foul = false;
        audio.play(Sound::Cue, 0.25 + 0.6 * self.power, self.pan(self.cue_pos()));
        self.rest = 0.0;
        self.enter(Phase::Rolling);
    }

    fn pan(&self, p: Vec3) -> f64 {
        p.y / (self.world.length / 2.0)
    }

    /// How far the cue is drawn back, 0 to 1, for drawing it.
    pub fn pull(&self) -> f64 {
        match self.phase {
            Phase::Stroke { t } => {
                let k = t / STROKE;
                if k < 0.7 { (k / 0.7 * PI / 2.0).sin() * self.power } else { self.power * (1.0 - (k - 0.7) / 0.3) }
            }
            Phase::Aim => self.power * 0.35,
            _ => 0.0,
        }
    }

    pub fn tick(&mut self, dt: f64, audio: &Audio) {
        self.since += dt;
        match self.phase {
            Phase::Think { t, from, to } => {
                let t = t + dt * if self.fast { 4.0 } else { 1.0 };
                let k = ((t - 0.25) / 0.8).clamp(0.0, 1.0);
                self.angle = wrap(from + (to - from) * k * k * (3.0 - 2.0 * k));
                self.phase = Phase::Think { t, from, to };
                if t > 1.35 {
                    self.angle = wrap(to);
                    self.enter(Phase::Stroke { t: 0.0 });
                }
            }
            Phase::Stroke { t } => {
                self.phase = Phase::Stroke { t: t + dt };
                if t + dt >= STROKE {
                    self.shoot(audio);
                }
            }
            Phase::Rolling => {
                self.rest += dt * PACE * if self.fast { 4.0 } else { 1.0 };
                while self.rest >= TIMESTEP {
                    self.rest -= TIMESTEP;
                    let moving = self.world.step(TIMESTEP);
                    self.sounds(audio);
                    if !moving {
                        self.settle(audio);
                        break;
                    }
                }
            }
            _ => {}
        }
    }

    fn sounds(&self, audio: &Audio) {
        for l in self.world.log.last_step() {
            match l.event {
                Event::Balls { pos, v, .. } => {
                    let s = (pos[0] - pos[1]).unit().dot(v[0] - v[1]).abs() / MAX_SPEED;
                    audio.play(Sound::Ball, 3.0 * 1.75 * (0.3 * s + 0.7 * s * s), self.pan(pos[0]));
                }
                Event::Wall { pos, v, .. } => {
                    // the cloth is a wall as well; it only thuds when a ball drops on it
                    let flat = v.x.hypot(v.y);
                    let near_cushion = pos.x.abs() > self.world.length / 4.0 - BALL_D || pos.y.abs() > self.world.length / 2.0 - BALL_D;
                    let s = if near_cushion { flat } else { (v.z.abs() - 0.4).max(0.0) } / MAX_SPEED;
                    audio.play(Sound::Cushion, 1.6 * (0.3 * s + 0.7 * s * s), self.pan(pos));
                }
                Event::Out { .. } => audio.play(Sound::Pocket, 0.6, 0.0),
            }
        }
    }

    /// Everything lies still: the rules have their say.
    fn settle(&mut self, audio: &Audio) {
        let before = self.m.turn;
        let verdict = self.m.judge(&mut self.world);
        table::part_balls(&mut self.world);
        log::info!("{verdict:?}, turn {}, scores {:?}, to play {}", self.m.turn, self.m.players.each_ref().map(|p| p.score), self.m.to_play);
        self.foul = verdict.foul;
        self.message = if verdict.foul { format!("Foul! {}", verdict.text) } else { verdict.text };
        if self.m.over() {
            let [a, b] = &self.m.players;
            let end = match (a.winner, b.winner) {
                (true, true) => "A draw.".to_string(),
                (w, _) => {
                    let name = if w { &a.name } else { &b.name };
                    if name == "You" { "You win!".into() } else { format!("{name} wins!") }
                }
            };
            self.message = format!("{} {end}", self.message).trim().to_string();
            audio.play(Sound::Win, 0.7, 0.0);
        } else if verdict.foul {
            audio.play(Sound::Foul, 0.6, 0.0);
        }
        if before != self.m.turn || self.m.over() {
            self.fast = false;
        }
        self.begin_turn();
    }

    pub fn snapshot(&self) -> String {
        format!(
            "{:?} {:?} turn {} shots {} angle {:.1} power {:.2} scores {:?} in game {}",
            self.m.kind,
            self.phase,
            self.m.turn,
            self.shots,
            self.angle.to_degrees(),
            self.power,
            self.m.players.each_ref().map(|p| p.score),
            self.world.balls.iter().filter(|b| b.in_game).count()
        )
    }
}

fn wrap(a: f64) -> f64 {
    (a + PI).rem_euclid(2.0 * PI) - PI
}

/// Where the shot goes, for the aiming lines.
pub struct Guide {
    /// centre of the cue ball when it first touches something
    pub stop: Vec3,
    /// the ball it touches and the way that one leaves
    pub ball: Option<(usize, Vec3, Vec3)>,
    /// the way the cue ball goes on
    pub after: Vec3,
}

pub fn guide(g: &Game) -> Guide {
    let (from, d) = (g.cue_pos(), g.dir());
    let r = BALL_D / 2.0;
    let (w2, l2) = (g.world.length / 4.0 - r, g.world.length / 2.0 - r);
    let mut far = f64::MAX;
    let mut after = d;
    for (p, dv, lim, bounce) in [(from.x, d.x, w2, v(-d.x, d.y, 0.0)), (from.y, d.y, l2, v(d.x, -d.y, 0.0))] {
        if dv.abs() > 1e-9 {
            let t = (lim * dv.signum() - p) / dv;
            if t < far {
                far = t.max(0.0);
                after = bounce;
            }
        }
    }
    let mut ball = None;
    for b in g.world.balls.iter().filter(|b| b.in_game && b.nr != g.cue_nr()) {
        let to = b.r - from;
        let along = to.dot(d);
        let off = (to.abs_sq() - along * along).max(0.0);
        if along > 0.0 && off < BALL_D * BALL_D {
            let t = along - (BALL_D * BALL_D - off).sqrt();
            if t < far {
                far = t.max(0.0);
                let way = (b.r - (from + d.scale(far))).unit();
                ball = Some((b.nr, b.r, way));
                after = d.ncomp(way);
            }
        }
    }
    Guide { stop: from + d.scale(far), ball, after }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quiet(kind: Kind) -> Game {
        Game::new(kind, table::SIZES[0].1, [None, None], 7)
    }

    #[test]
    fn a_straight_shot_goes_where_the_cue_points() {
        let mut g = quiet(Kind::Eight);
        g.act();
        g.angle = 0.3;
        g.power = 0.3;
        let from = g.cue_pos();
        let (vel, w) = g.stroke();
        assert_eq!(w, v(0.0, 0.0, 0.0));
        assert!((vel.x.atan2(vel.y) - 0.3).abs() < 1e-12);
        g.world.ball_mut(0).v = vel;
        for _ in 0..10 {
            g.world.step(TIMESTEP);
        }
        let d = g.cue_pos() - from;
        assert!((d.x.atan2(d.y) - 0.3).abs() < 1e-6);
    }

    #[test]
    fn follow_runs_on_and_draw_comes_back() {
        // a full hit on a ball straight ahead, struck high and struck low
        let end = |up: f64| {
            let mut g = quiet(Kind::Carom);
            g.world.balls[0].r = v(0.0, -0.4, 0.0);
            g.world.balls[1].r = v(0.0, 0.0, 0.0);
            g.world.balls[2].r = v(0.4, 0.9, 0.0);
            g.angle = 0.0;
            g.power = 0.35;
            g.spin = (0.0, up);
            let (vel, w) = g.stroke();
            let b = g.world.ball_mut(0);
            (b.v, b.w) = (vel, w);
            while g.world.log.first_hit().is_none() {
                g.world.step(TIMESTEP);
            }
            for _ in 0..60 {
                g.world.step(TIMESTEP);
            }
            g.cue_pos().y
        };
        let (high, low) = (end(0.012), end(-0.012));
        assert!(high > 0.0, "topspin follows: {high}");
        assert!(low < -0.06, "backspin draws back: {low}");
    }

    #[test]
    fn the_guide_tells_where_the_ball_goes() {
        let mut g = quiet(Kind::Eight);
        g.act();
        g.world.balls.truncate(2);
        g.world.balls[1].r = v(0.2, 0.3, 0.0);
        g.world.balls[0].r = v(0.0, -0.3, 0.0);
        g.angle = (0.2f64 - 0.02).atan2(0.6);
        g.power = 0.25;
        let (nr, _, way) = guide(&g).ball.expect("it hits");
        let from = g.world.ball(nr).r;
        g.world.ball_mut(0).v = g.stroke().0;
        for _ in 0..80 {
            g.world.step(TIMESTEP);
        }
        let went = (g.world.ball(nr).r - from).unit();
        assert!(went.angle(way).to_degrees() < 4.0, "{went:?} for {way:?}");
    }

    #[test]
    fn computers_finish_every_game() {
        std::thread::scope(|s| {
            for kind in table::KINDS {
                for seed in 1..=3 {
                    s.spawn(move || {
                        let audio = Audio::silent();
                        let mut g = Game::new(kind, table::SIZES[0].1, [Some(Level::Hard), Some(Level::Normal)], seed);
                        let mut n = 0;
                        while g.phase != Phase::Over {
                            g.tick(0.1, &audio);
                            n += 1;
                            assert!(n < 400_000, "{kind:?} seed {seed}: {}", g.snapshot());
                        }
                        assert!(g.m.over());
                    });
                }
            }
        });
    }
}
