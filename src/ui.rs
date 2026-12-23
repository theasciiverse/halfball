//! The screens: menu, table, help; and the state they share.

use crate::audio::Audio;
use crate::game::{self, Game, LEVELS, Level, MAX_SPIN, Phase};
use crate::physics::BALL_D;
use crate::rng::Rng;
use crate::rules::{COLORS, Group, is_red};
use crate::scene::{Cue, Paint, Piece, Scene, paint};
use crate::table::{self, KINDS, Kind, SIZES};
use crate::vec::{EZ, Vec3, v};
use crate::view::{Camera, Lines, Picture, Renderer, blit, rgb};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use std::f64::consts::PI;

pub const MIN: (u16, u16) = (80, 24);

const TEXT: Color = Color::Rgb(214, 220, 206);
const DIM: Color = Color::Rgb(120, 132, 122);
const GREEN: Color = Color::Rgb(90, 220, 130);
const AMBER: Color = Color::Rgb(255, 190, 70);
const RED: Color = Color::Rgb(255, 95, 80);
const BAR: Color = Color::Rgb(12, 20, 17);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Menu,
    Table,
    Help,
}

/// From above, the whole table at an angle, or down the cue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Above,
    Around,
    Cue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rival {
    Cpu(Level),
    Friend,
    Watch,
}

const RIVALS: [Rival; 5] = [Rival::Cpu(LEVELS[0]), Rival::Cpu(LEVELS[1]), Rival::Cpu(LEVELS[2]), Rival::Friend, Rival::Watch];

impl Rival {
    fn name(self) -> String {
        match self {
            Rival::Cpu(l) => format!("Computer, {}", l.name().to_lowercase()),
            Rival::Friend => "A friend, at this keyboard".into(),
            Rival::Watch => "Watch two computers".into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    Continue,
    Play,
    Kind,
    Rival,
    Size,
    Help,
    Quit,
}

/// The camera behind the cue, gliding after what it should look at.
#[derive(Clone, Copy, Debug)]
struct Glide {
    at: Vec3,
    angle: f64,
    dist: f64,
    pitch: f64,
}

pub struct App {
    pub screen: Screen,
    pub game: Option<Game>,
    pub audio: Audio,
    pub kind: Kind,
    pub rival: Rival,
    pub size: usize,
    pub view: View,
    pub picture: Picture,
    /// 0 no aiming lines, 1 the cue ball's way only, 2 all of them
    pub guide: u8,
    pub demo: bool,
    pub quit: bool,
    menu: usize,
    clock: f64,
    /// chosen distance and height of the camera behind the cue
    dist: f64,
    pitch: f64,
    glide: Option<Glide>,
    /// the turned table: from which side, how high, how near
    turn: (f64, f64, f64),
    /// where the right button last dragged the table
    grip: Option<(u16, u16)>,
    rack: Option<(Kind, usize, Scene)>,
    renderer: Renderer,
    rng: Rng,
    streak: (f64, u32),
    /// where a pull on the cue with the mouse began, and the power before it
    pull: Option<((u16, u16), f64)>,
}

/// The table's part of the screen: all but the top row and the bottom two.
pub fn table_area(a: Rect) -> Rect {
    Rect::new(a.x, a.y + 1, a.width, a.height.saturating_sub(3))
}

impl App {
    pub fn new(audio: Audio, seed: u64) -> App {
        App {
            screen: Screen::Menu,
            game: None,
            audio,
            kind: Kind::Eight,
            rival: Rival::Cpu(Level::Normal),
            size: 0,
            view: View::Above,
            picture: Picture::Mosaic,
            guide: 2,
            demo: false,
            quit: false,
            menu: 0,
            clock: 0.0,
            dist: 0.75,
            pitch: 0.33,
            glide: None,
            turn: (0.4 - PI / 2.0, 0.7, 1.0),
            grip: None,
            rack: None,
            renderer: Renderer::default(),
            rng: Rng::new(seed),
            streak: (0.0, 0),
            pull: None,
        }
    }

    pub fn renderer(&mut self) -> &mut Renderer {
        &mut self.renderer
    }

    pub fn start(&mut self) {
        let cpu = match self.rival {
            Rival::Cpu(l) => [None, Some(l)],
            Rival::Friend => [None, None],
            Rival::Watch => [Some(Level::Hard), Some(Level::Normal)],
        };
        self.game = Some(Game::new(self.kind, SIZES[self.size].1, cpu, self.rng.bits()));
        self.screen = Screen::Table;
        self.glide = None;
        self.pull = None;
    }

    pub fn tick(&mut self, dt: f64) {
        self.clock += dt;
        if self.screen != Screen::Table {
            return;
        }
        let Some(g) = &mut self.game else { return };
        g.tick(dt, &self.audio);
        if self.demo {
            self.view = [View::Above, View::Around, View::Cue][g.shots as usize / 2 % 3];
            if g.phase == Phase::Over && g.since > 4.0 {
                let i = KINDS.iter().position(|&k| k == self.kind).unwrap();
                self.kind = KINDS[(i + 1) % KINDS.len()];
                self.start();
                return;
            }
        }
        // where the camera behind the cue wants to be
        let want = match g.phase {
            Phase::Rolling | Phase::Over => {
                let old = self.glide.unwrap_or(Glide { at: g.cue_pos(), angle: g.angle, dist: self.dist, pitch: self.pitch });
                Glide { at: old.at, angle: g.angle, dist: self.dist.max(1.1), pitch: self.pitch.max(0.55) }
            }
            _ => Glide { at: g.cue_pos(), angle: g.angle, dist: self.dist, pitch: self.pitch },
        };
        let k = 1.0 - (-dt * 7.0).exp();
        let c = self.glide.get_or_insert(want);
        let turn = (want.angle - c.angle + PI).rem_euclid(2.0 * PI) - PI;
        *c = if (want.at - c.at).abs() < 1e-4 && turn.abs() < 1e-4 && (want.dist - c.dist).abs() < 1e-3 && (want.pitch - c.pitch).abs() < 1e-3 {
            want
        } else {
            Glide {
                at: c.at + (want.at - c.at).scale(k),
                angle: c.angle + turn * k,
                dist: c.dist + (want.dist - c.dist) * k,
                pitch: c.pitch + (want.pitch - c.pitch) * k,
            }
        };
    }

    // ---- input ----------------------------------------------------------

    fn items(&self) -> Vec<Item> {
        let mut v = vec![Item::Play, Item::Kind, Item::Rival, Item::Size, Item::Help, Item::Quit];
        if self.game.as_ref().is_some_and(|g| g.phase != Phase::Over) {
            v.insert(0, Item::Continue);
        }
        v
    }

    pub fn menu_move(&mut self, by: i32) {
        self.menu = (self.menu as i32 + by).rem_euclid(self.items().len() as i32) as usize;
    }

    pub fn menu_change(&mut self, by: i32) {
        fn turn<T: Copy + PartialEq>(all: &[T], now: T, by: i32) -> T {
            let i = all.iter().position(|&x| x == now).unwrap_or(0) as i32;
            all[(i + by).rem_euclid(all.len() as i32) as usize]
        }
        match self.items()[self.menu] {
            Item::Kind => self.kind = turn(&KINDS, self.kind, by),
            Item::Rival => self.rival = turn(&RIVALS, self.rival, by),
            Item::Size => self.size = (self.size as i32 + by).rem_euclid(SIZES.len() as i32) as usize,
            _ => {}
        }
    }

    pub fn menu_pick(&mut self) {
        match self.items()[self.menu] {
            Item::Continue => self.screen = Screen::Table,
            Item::Play => self.start(),
            Item::Help => self.screen = Screen::Help,
            Item::Quit => self.quit = true,
            _ => self.menu_change(1),
        }
    }

    pub fn menu_at(&mut self, area: Rect, x: u16, y: u16) -> bool {
        let b = menu_box(area, self.items().len() as u16);
        let row = y.wrapping_sub(b.y + 5);
        let hit = x >= b.x && x < b.right() && (row as usize) < self.items().len();
        if hit {
            self.menu = row as usize;
        }
        hit
    }

    pub fn back(&mut self) {
        match self.screen {
            Screen::Menu => self.quit = true,
            Screen::Help => self.screen = if self.game.is_some() && self.menu == usize::MAX { Screen::Table } else { Screen::Menu },
            Screen::Table => {
                self.pull = None;
                self.screen = Screen::Menu;
            }
        }
        self.menu = 0;
    }

    pub fn help(&mut self) {
        self.menu = if self.screen == Screen::Table { usize::MAX } else { 0 };
        self.screen = Screen::Help;
    }

    /// Arrow left and right (or the pad): turn the cue, or move the ball in
    /// hand. Holding the key turns faster and faster.
    pub fn steer(&mut self, x: f64, y: f64, fine: bool) {
        let quick = self.clock - self.streak.0 < 0.15;
        self.streak = (self.clock, if quick { self.streak.1 + 1 } else { 0 });
        let by = self.across(x, -y);
        let Some(g) = &mut self.game else { return };
        if g.phase == Phase::Place {
            let k = if fine { 0.002 } else { 0.01 };
            let to = g.cue_pos() + by.scale(k);
            g.place(to);
        } else if x != 0.0 {
            let step = match (fine, self.streak.1) {
                (true, _) => 0.05,
                (_, 0..6) => 0.5,
                (_, 6..20) => 1.0,
                _ => 2.5,
            };
            g.turn_cue(x * step * PI / 180.0);
        } else {
            g.add_power(-y * if fine { 0.01 } else { 0.03 });
        }
    }

    pub fn zoom(&mut self, by: f64) {
        if self.view == View::Around {
            self.turn.2 = (self.turn.2 * (1.0 - by)).clamp(1.0, 4.0);
        } else {
            self.dist = (self.dist * (1.0 + by)).clamp(0.35, 2.2);
        }
    }
    pub fn raise(&mut self, by: f64) {
        if self.view == View::Around {
            self.turn.1 = (self.turn.1 + by).clamp(0.2, 1.5);
        } else {
            self.pitch = (self.pitch + by).clamp(0.12, 1.35);
        }
    }
    pub fn next_view(&mut self) {
        self.view = match self.view {
            View::Above => View::Around,
            View::Around => View::Cue,
            View::Cue => View::Above,
        };
        log::info!("view {:?}", self.view);
    }

    /// Turn and tip the table; from another view this starts where that one
    /// looks from.
    pub fn turn_table(&mut self, turn: f64, tip: f64) {
        if self.view != View::Around {
            (self.turn.0, self.turn.1) = match self.view {
                View::Cue => (self.heading(), self.pitch.max(0.4)),
                _ => (self.heading(), 1.5),
            };
            self.view = View::Around;
            log::info!("view {:?}", self.view);
        }
        self.turn.0 = (self.turn.0 + turn).rem_euclid(2.0 * PI);
        self.raise(tip);
    }

    pub fn grab(&mut self, x: u16, y: u16) {
        self.grip = Some((x, y));
    }

    /// The right button drags the table round, and up and down.
    pub fn haul(&mut self, x: u16, y: u16) {
        if let Some((a, b)) = self.grip.replace((x, y)) {
            self.turn_table((x as f64 - a as f64) * 0.02, (y as f64 - b as f64) * 0.04);
        }
    }

    /// Which way on the table is up on the screen, as an angle.
    fn heading(&self) -> f64 {
        match self.view {
            View::Above => -PI / 2.0,
            View::Around => self.turn.0,
            View::Cue => self.game.as_ref().map_or(0.0, |g| g.angle),
        }
    }

    /// So far to the right and up on the screen, on the table.
    pub fn across(&self, right: f64, up: f64) -> Vec3 {
        let (s, c) = self.heading().sin_cos();
        v(c * right + s * up, c * up - s * right, 0.0)
    }

    fn camera(&self, area: Rect) -> Option<Camera> {
        let g = self.game.as_ref()?;
        let t = table_area(area);
        Some(match self.glide {
            Some(c) if self.view == View::Cue => Camera::eye(t, c.at, c.angle, c.dist, c.pitch),
            c if self.view == View::Around => Camera::around(t, g.world.length, self.turn.0, self.turn.1, self.turn.2, c.map_or(g.cue_pos(), |c| c.at)),
            _ => Camera::top(t, g.world.length),
        })
    }

    fn pick(&self, area: Rect, x: u16, y: u16) -> Option<Vec3> {
        let t = table_area(area);
        self.camera(area)?.pick(x as f64 - t.x as f64 + 0.5, y as f64 - t.y as f64 + 0.5)
    }

    /// The mouse points: aim there, or carry the ball in hand there.
    pub fn point(&mut self, area: Rect, x: u16, y: u16) {
        let Some(p) = self.pick(area, x, y) else { return };
        let aims = self.view != View::Cue;
        let Some(g) = &mut self.game else { return };
        if g.phase == Phase::Place {
            g.place(p);
        } else if aims && self.pull.is_none() {
            g.aim_at(p);
        }
    }

    pub fn press(&mut self, area: Rect, x: u16, y: u16) {
        self.point(area, x, y);
        let Some(g) = &mut self.game else { return };
        if g.phase == Phase::Place {
            g.act();
        } else if g.can_aim() {
            self.pull = Some(((x, y), g.power));
        }
    }

    /// Pulling the mouse away from where it was pressed draws the cue back.
    pub fn drag(&mut self, x: u16, y: u16) {
        if let (Some((from, _)), Some(g)) = (self.pull, &mut self.game) {
            g.set_power(pulled(from, (x, y)));
        }
    }

    pub fn release(&mut self, x: u16, y: u16) {
        let Some((from, before)) = self.pull.take() else { return };
        let Some(g) = &mut self.game else { return };
        if pulled(from, (x, y)) >= 0.08 {
            g.act();
        } else {
            g.set_power(before);
        }
    }

    // ---- drawing --------------------------------------------------------

    pub fn draw(&mut self, area: Rect, buf: &mut Buffer) {
        if area.width < MIN.0 || area.height < MIN.1 {
            let s = format!("Half Ball needs {}x{}; this window is {}x{}", MIN.0, MIN.1, area.width, area.height);
            put(buf, area, area.x, area.y + area.height / 2, &s, Style::new().fg(AMBER));
            return;
        }
        match self.screen {
            Screen::Table if self.game.is_some() => self.draw_table(area, buf),
            Screen::Help => {
                self.backdrop(area, buf);
                draw_help(area, buf);
            }
            _ => {
                self.backdrop(area, buf);
                self.draw_menu(area, buf);
            }
        }
    }

    /// The racked table, turning slowly.
    fn backdrop(&mut self, area: Rect, buf: &mut Buffer) {
        if self.rack.as_ref().is_none_or(|r| (r.0, r.1) != (self.kind, self.size)) {
            let w = table::world(self.kind, SIZES[self.size].1, &mut Rng::new(3));
            self.rack = Some((self.kind, self.size, scene_of(self.kind, &w)));
        }
        let (_, _, scene) = self.rack.as_ref().unwrap();
        let l = scene.length;
        // turned fifteen times a second: enough for a slow drift, light on the
        // terminal. The table fills the room to the right of the panel.
        let clock = (self.clock * 15.0).floor() / 15.0;
        let room = Rect { width: area.width.saturating_sub(55).max(45), ..area };
        let mut cam = Camera::around(room, l, 0.6 + clock * 0.06, 0.62, 1.0, v(0.0, 0.0, 0.0));
        if let Camera::Eye { w, .. } = &mut cam {
            *w = 2.0 * area.width as f64 - room.width as f64;
        }
        blit(self.renderer.cells(scene, cam, self.picture, area), area, buf);
    }

    fn draw_menu(&self, area: Rect, buf: &mut Buffer) {
        let items = self.items();
        let b = menu_box(area, items.len() as u16);
        panel(buf, b);
        center(buf, b, b.y + 1, "H A L F   B A L L", Style::new().fg(GREEN).add_modifier(Modifier::BOLD));
        center(buf, b, b.y + 3, "8-ball, 9-ball, carom and snooker", Style::new().fg(DIM));
        for (i, item) in items.iter().enumerate() {
            let on = i == self.menu;
            let (name, value) = match item {
                Item::Continue => ("Continue", String::new()),
                Item::Play => ("Play", String::new()),
                Item::Kind => ("Game", self.kind.name().into()),
                Item::Rival => ("Against", self.rival.name()),
                Item::Size => ("Table", SIZES[self.size].0.into()),
                Item::Help => ("How to play", String::new()),
                Item::Quit => ("Quit", String::new()),
            };
            let y = b.y + 5 + i as u16;
            let st = Style::new().fg(if on { AMBER } else { TEXT });
            put(buf, b, b.x + 3, y, if on { "▸" } else { " " }, st);
            put(buf, b, b.x + 5, y, name, st);
            if !value.is_empty() {
                put(buf, b, b.x + 16, y, &if on { format!("◂ {value} ▸") } else { format!("  {value}") }, st);
            }
        }
        center(buf, b, b.bottom() - 2, "arrows choose and change, Enter picks", Style::new().fg(DIM));
    }

    fn draw_table(&mut self, area: Rect, buf: &mut Buffer) {
        let cam = self.camera(area).unwrap();
        let t = table_area(area);
        let g = self.game.as_ref().unwrap();
        let mut scene = scene_of(g.m.kind, &g.world);
        let still = !matches!(g.phase, Phase::Rolling);
        let cue = matches!(g.phase, Phase::Aim | Phase::Think { .. } | Phase::Stroke { .. });
        if cue {
            // the cue, drawn back by the power, striking where the spin is set
            let slope = g.slope.to_radians();
            let back = g.dir().scale(-slope.cos()) + EZ.scale(slope.sin());
            let right = v(g.angle.cos(), -g.angle.sin(), 0.0);
            let tip = g.cue_pos() + right.scale(g.spin.0) + EZ.scale(g.spin.1) + back.scale(BALL_D / 2.0 + 0.008 + 0.22 * g.pull());
            scene.cue = Some(Cue { tip, dir: back });
        }
        let cells = self.renderer.cells(&scene, cam, self.picture, t);
        blit(cells, t, buf);
        if still && (cue || g.phase == Phase::Place) {
            let mut lines = Lines::new(cam, &scene, t);
            if g.phase == Phase::Place {
                hand_area(&mut lines, g);
                lines.ring(g.cue_pos(), BALL_D * 0.95, [255, 200, 90]);
            } else if self.guide > 0 && (g.human() || self.demo) {
                aim_lines(&mut lines, g, self.guide);
            }
            lines.finish(cells, buf);
        }
        if still {
            numbers(buf, t, &cam, &scene);
        }
        header(buf, Rect::new(area.x, area.y, area.width, 1), g);
        footer(buf, Rect::new(area.x, area.bottom() - 2, area.width, 2), g, self.audio.muted);
        if g.phase == Phase::Over && g.since > 0.6 {
            let b = Rect::new(area.x + area.width / 2 - 24, area.y + area.height / 2 - 3, 48, 6);
            panel(buf, b);
            center(buf, b, b.y + 1, &g.message, Style::new().fg(AMBER).add_modifier(Modifier::BOLD));
            center(buf, b, b.y + 2, &scores(g), Style::new().fg(TEXT));
            center(buf, b, b.y + 4, "Enter: play again   Esc: menu", Style::new().fg(DIM));
        }
    }
}

fn pulled(a: (u16, u16), b: (u16, u16)) -> f64 {
    let (x, y) = (b.0 as f64 - a.0 as f64, 2.0 * (b.1 as f64 - a.1 as f64));
    (x.hypot(y) / 30.0).min(1.0)
}

fn scene_of(kind: Kind, w: &crate::physics::World) -> Scene {
    let balls = w.balls.iter().filter(|b| b.in_game).map(|b| Piece { nr: b.nr, r: b.r, b: b.b }).collect();
    Scene { kind, length: w.length, balls, cue: None }
}

/// Outline of where the cue ball may be put down.
fn hand_area(lines: &mut Lines, g: &Game) {
    const C: [u8; 3] = [150, 170, 150];
    let l = g.world.length;
    match g.m.kind {
        Kind::Eight | Kind::Nine => {
            let (x, y) = (l / 4.0, -l / 4.0);
            lines.line(v(-x, y, 0.0), v(x, y, 0.0), 0.06, C);
        }
        Kind::Snooker => {
            let (y, r) = (table::baulk(l), table::d_radius(l));
            lines.line(v(-r, y, 0.0), v(r, y, 0.0), 0.0, C);
            for i in 0..80 {
                let at = |i: i32| {
                    let a = PI + i as f64 / 80.0 * PI;
                    v(r * a.cos(), y + r * a.sin(), 0.0)
                };
                lines.line(at(i), at(i + 1), 0.0, C);
            }
        }
        Kind::Carom => {}
    }
}

fn aim_lines(lines: &mut Lines, g: &Game, level: u8) {
    const WAY: [u8; 3] = [235, 240, 225];
    const BALL: [u8; 3] = [255, 200, 90];
    const AFTER: [u8; 3] = [140, 200, 220];
    let gd = game::guide(g);
    let l = g.world.length;
    lines.line(g.cue_pos() + g.dir().scale(BALL_D * 0.6), gd.stop, 0.05, WAY);
    if level < 2 {
        return;
    }
    lines.ring(gd.stop, BALL_D / 2.0, WAY);
    if let Some((_, at, way)) = gd.ball {
        lines.line(at + way.scale(BALL_D * 0.6), reach(l, at, way, 0.9), 0.0, BALL);
    }
    if gd.after.abs() > 0.05 {
        let u = gd.after.unit();
        lines.line(gd.stop + u.scale(BALL_D * 0.6), reach(l, gd.stop, u, 0.10 + 0.25 * gd.after.abs()), 0.03, AFTER);
    }
}

/// `far` metres on from `p`, or up to the cushion.
fn reach(l: f64, p: Vec3, d: Vec3, far: f64) -> Vec3 {
    let r = BALL_D / 2.0;
    let t = |p: f64, d: f64, lim: f64| if d.abs() < 1e-9 { f64::MAX } else { ((lim - r) * d.signum() - p) / d };
    p + d.scale(t(p.x, d.x, l / 4.0).min(t(p.y, d.y, l / 2.0)).min(far).max(0.0))
}

fn bytes(c: [f32; 3]) -> [u8; 3] {
    c.map(|x| (x.powf(0.8) * 255.0) as u8)
}

/// Colors for a ball's number: solids on their color, stripes the other way
/// round.
fn chip(kind: Kind, nr: usize) -> (Color, Color) {
    let bright = |c: [f32; 3]| c[0] * 0.5 + c[1] * 0.9 + c[2] * 0.2 > 0.75;
    match paint(kind, nr) {
        Paint::Solid(c) | Paint::Plain(c) => (rgb(if bright(c) { [15, 15, 15] } else { [250, 250, 245] }), rgb(bytes(c))),
        Paint::Stripe(c) => (rgb(bytes(c.map(|x| x * 0.8))), rgb([244, 238, 220])),
    }
}

/// Numbers on balls at rest, where the ball is big enough to carry them.
fn numbers(buf: &mut Buffer, t: Rect, cam: &Camera, scene: &Scene) {
    if !matches!(scene.kind, Kind::Eight | Kind::Nine) {
        return;
    }
    for b in scene.balls.iter().filter(|b| b.nr != 0) {
        let Some((x, y, scale)) = cam.project(b.r) else { continue };
        let (o, d) = cam.ray(x, y);
        let behind = Scene { balls: scene.balls.iter().filter(|o| o.nr != b.nr).copied().collect(), ..scene.clone() };
        if scale * BALL_D < 1.6 || behind.hidden(o, d, (b.r - o).abs()) {
            continue;
        }
        let s = b.nr.to_string();
        let left = if s.len() == 1 { x.floor() } else { x.round() - 1.0 };
        if left < 0.0 || y < 0.0 || left + s.len() as f64 > t.width as f64 || y >= t.height as f64 {
            continue;
        }
        let (fg, bg) = chip(scene.kind, b.nr);
        put(buf, t, t.x + left as u16, t.y + y as u16, &s, Style::new().fg(fg).bg(bg).add_modifier(Modifier::BOLD));
    }
}

fn put(buf: &mut Buffer, clip: Rect, x: u16, y: u16, s: &str, st: Style) -> u16 {
    if y >= clip.bottom() || y < clip.y || x >= clip.right() {
        return x;
    }
    buf.set_stringn(x, y, s, (clip.right() - x) as usize, st).0
}

fn center(buf: &mut Buffer, b: Rect, y: u16, s: &str, st: Style) {
    let n = s.chars().count() as u16;
    put(buf, b, b.x + b.width.saturating_sub(n) / 2, y, s, st);
}

fn fill(buf: &mut Buffer, r: Rect, bg: Color) {
    for y in r.y..r.bottom() {
        for x in r.x..r.right() {
            if let Some(c) = buf.cell_mut((x, y)) {
                c.reset();
                c.set_char(' ').set_bg(bg);
            }
        }
    }
}

fn panel(buf: &mut Buffer, r: Rect) {
    fill(buf, r, BAR);
    let st = Style::new().fg(Color::Rgb(52, 110, 78));
    for x in r.x + 1..r.right() - 1 {
        put(buf, r, x, r.y, "─", st);
        put(buf, r, x, r.bottom() - 1, "─", st);
    }
    for y in r.y + 1..r.bottom() - 1 {
        put(buf, r, r.x, y, "│", st);
        put(buf, r, r.right() - 1, y, "│", st);
    }
    for (x, y, s) in [(r.x, r.y, "╭"), (r.right() - 1, r.y, "╮"), (r.x, r.bottom() - 1, "╰"), (r.right() - 1, r.bottom() - 1, "╯")] {
        put(buf, r, x, y, s, st);
    }
}

fn menu_box(area: Rect, items: u16) -> Rect {
    let (w, h) = (50, items + 9);
    Rect::new(area.x + 3, area.y + (area.height.saturating_sub(h)) / 2, w, h.min(area.height))
}

fn scores(g: &Game) -> String {
    let [a, b] = &g.m.players;
    match g.m.kind {
        Kind::Carom | Kind::Snooker => format!("{} {}, {} {}", a.name, a.score, b.name, b.score),
        _ => format!("{} shots", g.shots),
    }
}

fn header(buf: &mut Buffer, r: Rect, g: &Game) {
    fill(buf, r, BAR);
    let live = |f: &dyn Fn(usize) -> bool| -> Vec<usize> {
        let mut v: Vec<usize> = g.world.balls.iter().filter(|b| b.in_game && b.nr != 0 && f(b.nr)).map(|b| b.nr).collect();
        v.sort();
        v
    };
    for (i, p) in g.m.players.iter().enumerate() {
        // when it is over the mark stays with the winner
        let on = if g.phase == Phase::Over { p.winner } else { g.m.turn == i };
        let st = Style::new().bg(BAR).fg(if on { AMBER } else { DIM });
        // text and ball chips of one player, laid from the left or the right
        let mut parts: Vec<(String, Style)> = vec![(format!("{}{} ", if on { "▸ " } else { "  " }, p.name), st.add_modifier(Modifier::BOLD))];
        match g.m.kind {
            Kind::Eight => {
                let mut balls = if p.group == Group::Any { Vec::new() } else { live(&|n| p.group.has(n)) };
                if p.group != Group::Any && balls.is_empty() && g.phase != Phase::Over {
                    balls.push(8);
                }
                if p.group == Group::Any {
                    parts.push(("· open table".into(), st));
                }
                for n in balls {
                    let (fg, bg) = chip(g.m.kind, n);
                    parts.push((format!("{n:>2}"), Style::new().fg(fg).bg(bg)));
                    parts.push((" ".into(), st));
                }
            }
            Kind::Nine => {}
            Kind::Carom => {
                let (fg, bg) = chip(g.m.kind, p.cue);
                parts.push((format!(" {} ", p.score), Style::new().fg(fg).bg(bg)));
                parts.push((format!(" of {}", g.m.carom_points), st));
            }
            Kind::Snooker => parts.push((format!("{}", p.score), st.add_modifier(Modifier::BOLD))),
        }
        let len: u16 = parts.iter().map(|p| p.0.chars().count() as u16).sum();
        let mut x = if i == 0 { r.x } else { r.right().saturating_sub(len + 1) };
        for (s, st) in parts {
            x = put(buf, r, x, r.y, &s, st);
        }
    }
    let mid = match g.m.kind {
        Kind::Nine => {
            let left = live(&|_| true);
            let len = left.len() as u16 * 3;
            let mut x = r.x + (r.width - len) / 2;
            for n in left {
                let (fg, bg) = chip(g.m.kind, n);
                x = put(buf, r, x, r.y, &format!("{n:>2}"), Style::new().fg(fg).bg(bg)) + 1;
            }
            String::new()
        }
        Kind::Snooker => {
            let reds = live(&|n| is_red(n)).len();
            format!("play {}   reds left {reds}", COLORS.get(g.m.to_play).unwrap_or(&"nothing"))
        }
        k => k.name().into(),
    };
    center(buf, r, r.y, &mid, Style::new().bg(BAR).fg(TEXT));
}

fn footer(buf: &mut Buffer, r: Rect, g: &Game, muted: bool) {
    fill(buf, r, BAR);
    let base = Style::new().bg(BAR);
    let human = g.human();
    let doing = match g.phase {
        Phase::Place if human => "Ball in hand: move it with the arrows or the mouse, Space puts it down".to_string(),
        Phase::Aim if human => match game::guide(g).ball {
            Some((nr, ..)) if g.m.wanted(&g.world, nr) => format!("Aiming at {}", ball_name(g.m.kind, nr)),
            Some((nr, ..)) => format!("Aiming at {}: not a ball to play first!", ball_name(g.m.kind, nr)),
            None => "Aiming at a cushion".into(),
        },
        Phase::Think { .. } => format!("{} is aiming", g.m.player().name),
        Phase::Rolling if g.fast => "▸▸".into(),
        _ => String::new(),
    };
    let warn = doing.ends_with('!');
    let room = r.width - 9;
    let left = Rect { width: room, ..r };
    let x = put(buf, left, r.x + 1, r.y, &g.message, base.fg(if g.foul { RED } else { GREEN }));
    let gap = if g.message.is_empty() { 0 } else { 2 };
    put(buf, left, x + gap, r.y, &doing, base.fg(if warn { AMBER } else { TEXT }));
    // power
    let y = r.y + 1;
    let mut x = put(buf, left, r.x + 1, y, "Power ", base.fg(DIM));
    const W: usize = 20;
    let eighths = (g.power * (W * 8) as f64).round() as usize;
    for i in 0..W {
        let k = i as f64 / W as f64;
        let c = Color::Rgb((90.0 + 165.0 * k) as u8, (220.0 - 120.0 * k) as u8, 70);
        let full = eighths.saturating_sub(i * 8).min(8);
        let ch = [" ", "▏", "▎", "▍", "▌", "▋", "▊", "▉", "█"][full];
        x = put(buf, left, x, y, ch, Style::new().fg(c).bg(Color::Rgb(32, 44, 38)));
    }
    x = put(buf, left, x, y, &format!(" {:>3.0}%", g.power * 100.0), base.fg(TEXT));
    if g.slope > game::FLAT {
        x = put(buf, left, x, y, &format!("  Cue raised {:.0}°", g.slope), base.fg(TEXT));
    }
    let mut keys = match g.phase {
        Phase::Over => "Enter play again  V view  Esc menu",
        Phase::Rolling => "F faster  V view  Esc menu",
        _ if !human => "F faster  V view  Esc menu",
        Phase::Place => "Space put down  V view  ? help",
        _ => "Space shoot  WASD spin  H hint  V view  ? help",
    }
    .to_string();
    if muted {
        keys += "  (muted)";
    }
    put(buf, left, x + 3, y, &keys, base.fg(DIM));
    // where the tip strikes: a little cue ball in Braille
    let mut dots = [[(0u8, false); 4]; 2];
    const BIT: [[u8; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
    let mut dot = |x: f64, y: f64, tip: bool| {
        let (x, y) = ((x.round() as usize).min(7), (y.round() as usize).min(7));
        let c = &mut dots[y / 4][x / 2];
        c.0 |= BIT[x % 2][y % 4];
        c.1 |= tip;
    };
    for i in 0..32 {
        let a = i as f64 / 32.0 * 2.0 * PI;
        dot(3.5 + 3.5 * a.cos(), 3.5 + 3.5 * a.sin(), false);
    }
    let (sx, sy) = (3.5 + g.spin.0 / MAX_SPIN * 2.5, 3.5 - g.spin.1 / MAX_SPIN * 2.5);
    for (dx, dy) in [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)] {
        dot(sx + dx, sy + dy, true);
    }
    for (row, line) in dots.iter().enumerate() {
        for (col, &(bits, tip)) in line.iter().enumerate() {
            let s = char::from_u32(0x2800 + bits as u32).unwrap().to_string();
            put(buf, r, r.right() - 6 + col as u16, r.y + row as u16, &s, base.fg(if tip { AMBER } else { TEXT }));
        }
    }
}

fn ball_name(kind: Kind, nr: usize) -> String {
    match kind {
        Kind::Eight | Kind::Nine => format!("the {nr}"),
        Kind::Carom => format!("the {}", ["white", "yellow", "red"][nr]),
        Kind::Snooker if is_red(nr) => "a red".into(),
        Kind::Snooker => format!("the {}", COLORS[nr]),
    }
}

const HELP: [(&str, &str); 15] = [
    ("← →", "turn the cue; hold for faster, with Shift or , . finer"),
    ("↑ ↓", "power"),
    ("W A S D", "where the tip strikes: high follows, low draws back,"),
    ("", "left and right put side on; X back to the middle"),
    ("[ ]", "lower and raise the butt: a steep cue jumps the ball"),
    ("Space, Enter", "put the ball down, shoot"),
    ("Mouse", "point to aim, press and pull back, let go to shoot;"),
    ("", "the wheel sets the power"),
    ("V", "next view: from above, the table turned, down the cue"),
    ("Q E", "turn the table; or drag it with the right mouse button"),
    ("PgUp PgDn + -", "the camera: higher, lower, nearer, farther"),
    ("G", "aiming lines: all, one, none"),
    ("H   B", "hint; pick the ball in hand up again"),
    ("F   M   P", "faster; sound; picture: Mosaic or half blocks"),
    ("Esc", "menu"),
];

fn draw_help(area: Rect, buf: &mut Buffer) {
    let (w, h) = (76, 21);
    let b = Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 2, w, h);
    panel(buf, b);
    center(buf, b, b.y + 1, "How to play", Style::new().fg(GREEN).add_modifier(Modifier::BOLD));
    for (i, (k, s)) in HELP.iter().enumerate() {
        put(buf, b, b.x + 3, b.y + 3 + i as u16, k, Style::new().fg(AMBER));
        put(buf, b, b.x + 18, b.y + 3 + i as u16, s, Style::new().fg(TEXT));
    }
    center(buf, b, b.bottom() - 2, "Esc goes back", Style::new().fg(DIM));
}
