//! Who plays on, who fouled, who won: ported from FooBillard's
//! `evaluate_move.c`.
//!
//! Copyright (C) 2001 Florian Berger
//! Copyright (C) 2010 - 2013 Holger Schaekel
//! Rust port (C) 2026 David and the Asciiverse contributors
//! GNU General Public License version 2.

use crate::physics::World;
use crate::table::{Kind, spot_snooker};
use crate::vec::{Vec3, v};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Any,
    Solids,
    Stripes,
}

impl Group {
    pub fn has(self, nr: usize) -> bool {
        match self {
            Group::Any => nr != 0 && nr != 8,
            Group::Solids => (1..8).contains(&nr),
            Group::Stripes => nr > 8,
        }
    }
    fn other(self) -> Group {
        match self {
            Group::Any => Group::Any,
            Group::Solids => Group::Stripes,
            Group::Stripes => Group::Solids,
        }
    }
}

/// What snooker asks for: a red, any color, then the colors in order (2 to
/// 7), and 8 when the frame is over.
pub const RED: usize = 0;
pub const ANY_COLOR: usize = 1;
pub const DONE: usize = 8;
pub const COLORS: [&str; 8] = ["red", "a color", "yellow", "green", "brown", "blue", "pink", "black"];

pub fn is_red(nr: usize) -> bool {
    nr == 1 || nr >= 8
}

/// The shot was played to the letter in snooker?
pub fn snooker_legal(to_play: usize, nr: usize) -> bool {
    match to_play {
        RED => is_red(nr),
        ANY_COLOR => !is_red(nr),
        c => nr == c,
    }
}

#[derive(Clone, Debug)]
pub struct Player {
    pub name: String,
    pub group: Group,
    /// may place the cue ball before the shot
    pub in_hand: bool,
    pub winner: bool,
    pub score: i32,
    /// number of the ball this player strikes
    pub cue: usize,
}

#[derive(Clone, Debug)]
pub struct Match {
    pub kind: Kind,
    pub players: [Player; 2],
    pub turn: usize,
    pub to_play: usize,
    /// points that win a carom game
    pub carom_points: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Verdict {
    pub foul: bool,
    pub text: String,
}

impl Match {
    pub fn new(kind: Kind, names: [String; 2]) -> Match {
        let mut cue = 0;
        let players = names.map(|name| {
            let p = Player { name, group: Group::Any, in_hand: false, winner: false, score: 0, cue };
            if kind == Kind::Carom {
                cue = 1;
            }
            p
        });
        let mut m = Match { kind, players, turn: 0, to_play: RED, carom_points: 10 };
        m.players[0].in_hand = kind.pockets();
        m
    }

    pub fn player(&self) -> &Player {
        &self.players[self.turn]
    }

    pub fn over(&self) -> bool {
        self.players.iter().any(|p| p.winner)
    }

    /// Balls the player at the table may aim for.
    pub fn wanted(&self, w: &World, nr: usize) -> bool {
        let live = |nr: usize| w.balls.iter().any(|b| b.nr == nr && b.in_game);
        if !live(nr) || nr == self.player().cue {
            return false;
        }
        match self.kind {
            Kind::Eight => {
                let g = self.player().group;
                g.has(nr) || (nr == 8 && !w.balls.iter().any(|b| b.in_game && g.has(b.nr)))
            }
            Kind::Nine => !(1..nr).any(live),
            Kind::Carom => true,
            Kind::Snooker => snooker_legal(self.to_play, nr),
        }
    }

    /// Judge the shot in the world's log, put balls back where the rules
    /// say, and pass the turn on.
    pub fn judge(&mut self, w: &mut World) -> Verdict {
        let mut say: Vec<String> = Vec::new();
        let foul = match self.kind {
            Kind::Eight => self.eight(w, &mut say),
            Kind::Nine => self.nine(w, &mut say),
            Kind::Carom => self.carom(w, &mut say),
            Kind::Snooker => self.snooker(w, &mut say),
        };
        w.log.clear();
        Verdict { foul, text: say.join(" ") }
    }

    /// Hand the table over (`next`) or let the player go on.
    fn pass(&mut self, next: bool, in_hand: bool) {
        self.players[self.turn].in_hand = false;
        if next {
            self.turn = 1 - self.turn;
            if in_hand {
                self.players[self.turn].in_hand = true;
            }
        }
    }

    fn eight(&mut self, w: &mut World, say: &mut Vec<String>) -> bool {
        let (full, half) = (w.log.out_full(), w.log.out_half());
        let me = self.turn;
        let group = self.players[me].group;
        let first = w.log.first_hit();
        let first_nr = first.map(|f| f.0);
        let mut foul = false;
        let mut next = true;
        if group != Group::Any && first_nr.is_some_and(|n| group.other().has(n)) {
            foul = true;
            say.push("The other player's ball was hit first.".into());
        }
        // on an open table the first pot settles who has what
        if group == Group::Any && full != half {
            let g = if half > full { Group::Stripes } else { Group::Solids };
            self.players[me].group = g;
            self.players[1 - me].group = g.other();
            next = false;
        }
        let group = self.players[me].group;
        let left = w.balls.iter().filter(|b| b.in_game && group.has(b.nr)).count();
        if first_nr == Some(8) && group != Group::Any && left > 0 {
            foul = true;
            say.push("The 8 was hit first.".into());
        }
        let l = w.length;
        let kitchen = move |p: Vec3| p.y < -l / 4.0;
        if self.players[me].in_hand && first.is_some_and(|(_, p)| kitchen(p)) && !w.log.wall_before_hit(kitchen) {
            foul = true;
            say.push("The first ball hit was behind the line.".into());
        }
        let own = match group {
            Group::Any => 0,
            Group::Solids => full,
            Group::Stripes => half,
        };
        if own > 0 {
            next = false;
            self.players[me].score += 1;
            say.push(if group == Group::Solids { "Solid potted.".into() } else { "Stripe potted.".into() });
        }
        if first.is_none() {
            foul = true;
            say.push("No ball was hit.".into());
        }
        if w.log.out(0) {
            foul = true;
            say.push("The cue ball is gone.".into());
        }
        if foul {
            w.ball_mut(0).stop_at(v(0.0, -l / 4.0, 0.0));
        }
        if w.log.out(8) {
            // the 8 alone and last wins, any other way loses
            let good = !foul && own == 0 && left == 0 && group != Group::Any;
            self.players[if good { me } else { 1 - me }].winner = true;
            say.clear();
            say.push(match (good, foul) {
                (true, _) => "The 8 is down.".into(),
                (_, true) => "The 8 went down on a foul.".into(),
                _ => "The 8 went down too early.".into(),
            });
        }
        self.pass(next || foul, foul);
        foul
    }

    fn nine(&mut self, w: &mut World, say: &mut Vec<String>) -> bool {
        let me = self.turn;
        let on_table = w.balls.iter().filter(|b| b.in_game && b.nr != 0).map(|b| b.nr);
        let lowest = on_table.chain(w.log.outs().filter(|&n| n != 0)).min();
        let first = w.log.first_hit().map(|f| f.0);
        let white = w.log.out(0);
        let next = !(first.is_some() && first == lowest && w.log.outs().next().is_some() && !white);
        let mut foul = false;
        if first.is_none() {
            foul = true;
            say.push("No ball was hit.".into());
        } else if first != lowest {
            foul = true;
            say.push(format!("The {} had to be hit first.", lowest.unwrap_or(9)));
        }
        if white {
            foul = true;
            say.push("The cue ball is gone.".into());
        }
        if foul {
            let l = w.length;
            w.ball_mut(0).stop_at(v(0.0, -l / 4.0, 0.0));
        }
        if w.log.out(9) {
            self.players[if foul { 1 - me } else { me }].winner = true;
            say.push("The 9 is down.".into());
        } else if !foul && !next {
            say.push("Potted.".into());
        }
        self.pass(next || foul, foul);
        foul
    }

    fn carom(&mut self, w: &mut World, say: &mut Vec<String>) -> bool {
        let me = self.turn;
        let mut hits = w.log.hits_of(self.players[me].cue);
        let first = hits.next();
        let both = first.is_some() && hits.any(|b| Some(b) != first);
        drop(hits);
        let l = w.length;
        let spots = [v(l / 2.0 / 4.0, -l / 4.0, 0.0), v(0.0, -l / 4.0, 0.0), v(0.0, l / 4.0, 0.0)];
        let mut foul = false;
        for (nr, spot) in spots.into_iter().enumerate() {
            if w.log.out(nr) {
                foul = true;
                w.ball_mut(nr).stop_at(spot);
                self.players[me].score -= 1;
                say.push(format!("The {} ball left the table.", ["white", "yellow", "red"][nr]));
            }
        }
        let good = both && !foul;
        if good {
            self.players[me].score += 1;
            say.push("Carom!".into());
            if self.players[me].score >= self.carom_points {
                self.players[me].winner = true;
            }
        }
        self.pass(!good, false);
        foul
    }

    fn snooker(&mut self, w: &mut World, say: &mut Vec<String>) -> bool {
        let me = self.turn;
        // a red counts as ball 1, whatever its number
        let first = w.log.first_hit().map(|f| if f.0 >= 8 { 1 } else { f.0 });
        let first_value = first.unwrap_or(0);
        self.players[me].in_hand = false;
        let reds = w.balls.iter().any(|b| b.in_game && is_red(b.nr));
        let outs: Vec<usize> = w.log.outs().collect();
        // colors come back after red and any-color shots, and when potted
        // out of turn
        let back = |w: &mut World, from: usize| {
            for nr in from..8 {
                if outs.contains(&nr) {
                    spot_snooker(w, nr);
                }
            }
        };
        let (mut foul, mut score, mut penalty) = (false, 0, 0);
        let mut hand = false;
        if outs.contains(&0) {
            foul = true;
            // FooBillard's value here is the raw number of the ball: above 7
            // is a red, which costs the least
            penalty = w.log.first_hit().map_or(0, |f| if f.0 <= 7 { f.0 } else { 4 });
            spot_snooker(w, 0);
            hand = true;
            say.push("The cue ball is gone.".into());
        }
        match self.to_play {
            RED => {
                if first != Some(1) {
                    foul = true;
                    penalty = penalty.max(first_value);
                }
                // the cue ball in the pocket has been counted
                for &o in &outs {
                    if is_red(o) {
                        score += 1;
                    } else {
                        foul = true;
                        penalty = penalty.max(o);
                    }
                }
                back(w, 2);
                self.to_play = ANY_COLOR;
                if foul {
                    say.push("A red had to be played.".into());
                } else if score > 0 {
                    say.push("Red potted.".into());
                }
            }
            ANY_COLOR => {
                if first == Some(1) {
                    foul = true;
                    penalty = penalty.max(7);
                }
                for &o in &outs {
                    if Some(o) == first {
                        score += o;
                    } else {
                        foul = true;
                        penalty = penalty.max(if o == 1 { 7 } else { o });
                    }
                }
                self.to_play = if reds { RED } else { 2 };
                back(w, 2);
                if foul {
                    say.push("A color had to be played.".into());
                } else if score > 0 {
                    say.push(format!("{} potted.", cap(COLORS[first_value])));
                }
            }
            c @ 2..DONE => {
                if first != Some(c) {
                    foul = true;
                    penalty = penalty.max(first_value).max(c);
                }
                for &o in &outs {
                    if o == c {
                        score += o;
                    } else {
                        foul = true;
                        penalty = penalty.max(first_value).max(c);
                    }
                }
                if !foul && score > 0 {
                    self.to_play += 1;
                }
                back(w, self.to_play);
                if foul {
                    say.push(format!("The {} had to be played.", COLORS[c]));
                } else if score > 0 {
                    say.push(format!("{} potted.", cap(COLORS[c])));
                }
            }
            _ => {}
        }
        if foul {
            self.players[1 - me].score += penalty.max(4) as i32;
            say.push(format!("{} away.", penalty.max(4)));
        } else {
            self.players[me].score += score as i32;
        }
        if score == 0 || foul {
            if reds {
                self.to_play = RED;
            } else if self.to_play <= ANY_COLOR {
                self.to_play = 2;
            }
            self.turn = 1 - me;
        }
        if hand {
            self.players[1 - me].in_hand = true;
        }
        if self.to_play == DONE {
            let (a, b) = (self.players[0].score, self.players[1].score);
            self.players[0].winner = a >= b;
            self.players[1].winner = b >= a;
        }
        foul
    }
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}
