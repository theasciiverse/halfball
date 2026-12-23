//! Cameras, and the scene into terminal cells.

use crate::mosaic::{self, N, SX, SY};
use crate::physics::BALL_D;
use crate::scene::{CUE_LEN, FRAME, Rgb, Scene};
use crate::table;
use crate::vec::{EZ, Vec3, v, ZERO};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

/// How a cell shows its samples.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picture {
    /// blocks, sextants and diagonal wedges, whichever fits best
    Mosaic,
    HalfBlocks,
}

/// Looks at the table: cells to rays, points to cells. All cell coordinates
/// are fractions counted from the picture's upper left corner, x in columns
/// and y in rows; a row is taken to be two columns high.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Camera {
    /// from straight above, the table's far end to the right
    Top { w: f64, h: f64, scale: f64 },
    Eye { w: f64, h: f64, focal: f64, at: Vec3, fwd: Vec3, right: Vec3, up: Vec3 },
}

impl Camera {
    pub fn top(area: Rect, length: f64) -> Camera {
        let (w, h) = (area.width as f64, area.height as f64);
        let scale = (w / (length + 2.0 * FRAME)).min(2.0 * h / (length / 2.0 + 2.0 * FRAME));
        Camera::Top { w, h, scale }
    }

    /// Behind `target` looking along `angle`, `dist` away and `pitch` above
    /// the table.
    pub fn eye(area: Rect, target: Vec3, angle: f64, dist: f64, pitch: f64) -> Camera {
        let (w, h) = (area.width as f64, area.height as f64);
        let flat = v(angle.sin(), angle.cos(), 0.0);
        let at = target - flat.scale(dist * pitch.cos()) + EZ.scale(dist * pitch.sin());
        // look a little past the cue ball: it sits just under the middle and
        // the far cushion near the top
        let fwd = (target + flat.scale(0.04 + dist * 0.12) - at).unit();
        let right = fwd.cross(EZ).unit();
        let up = right.cross(fwd);
        Camera::Eye { w, h, focal: 1.35 * (2.0 * h).max(w * 0.5), at, fwd, right, up }
    }

    /// The whole table from the side `angle` looks from, `pitch` above it, as
    /// big as fits; `zoom` over 1 goes nearer, towards `focus`.
    pub fn around(area: Rect, length: f64, angle: f64, pitch: f64, zoom: f64, focus: Vec3) -> Camera {
        let (w, h) = (area.width as f64, area.height as f64);
        let flat = v(angle.sin(), angle.cos(), 0.0);
        let back = EZ.scale(pitch.sin()) - flat.scale(pitch.cos());
        let fwd = back.scale(-1.0);
        let right = v(angle.cos(), -angle.sin(), 0.0);
        let up = right.cross(fwd);
        let focal = 1.35 * (2.0 * h).max(w * 0.5);
        let look = |mid: Vec3, dist: f64| Camera::Eye { w, h, focal, at: mid + back.scale(dist), fwd, right, up };
        let (x, y) = (length / 4.0 + FRAME, length / 2.0 + FRAME);
        let (mut mid, mut dist) = (ZERO, length * 2.0);
        // move and back off until the four corners just fill the picture
        for _ in 0..60 {
            let cam = look(mid, dist);
            let at = [v(-x, -y, 0.0), v(x, -y, 0.0), v(-x, y, 0.0), v(x, y, 0.0)].map(|p| cam.project(p));
            if at.iter().any(|c| c.is_none()) {
                dist *= 1.5;
                continue;
            }
            let (mut lo, mut hi) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
            for (cx, cy, _) in at.into_iter().flatten() {
                lo = (lo.0.min(cx), lo.1.min(cy));
                hi = (hi.0.max(cx), hi.1.max(cy));
            }
            // half steps: near corners grow faster than far ones shrink
            let metre = dist / focal * 0.5;
            mid = mid + right.scale(((lo.0 + hi.0) - w) / 2.0 * metre) - up.scale(((lo.1 + hi.1) - h) * metre);
            dist *= ((hi.0 - lo.0) / (w - 4.0)).max((hi.1 - lo.1) / (h - 2.0)).sqrt();
        }
        look(mid + (focus - mid).scale(1.0 - 1.0 / zoom), dist / zoom)
    }

    pub fn ray(&self, cx: f64, cy: f64) -> (Vec3, Vec3) {
        match *self {
            Camera::Top { w, h, scale } => (v((2.0 * cy - h) / scale, (cx - w / 2.0) / scale, 1.0), v(0.0, 0.0, -1.0)),
            Camera::Eye { w, h, focal, at, fwd, right, up } => {
                let d = fwd + right.scale((cx - w / 2.0) / focal) - up.scale((2.0 * cy - h) / focal);
                (at, d.unit())
            }
        }
    }

    /// Where a point shows, and how many columns wide a metre is there.
    pub fn project(&self, p: Vec3) -> Option<(f64, f64, f64)> {
        match *self {
            Camera::Top { w, h, scale } => Some((p.y * scale + w / 2.0, (p.x * scale + h) / 2.0, scale)),
            Camera::Eye { w, h, focal, at, fwd, right, up } => {
                let d = p - at;
                let z = d.dot(fwd);
                (z > 0.05).then(|| (w / 2.0 + focal * d.dot(right) / z, (h - focal * d.dot(up) / z) / 2.0, focal / z))
            }
        }
    }

    /// The point of the cloth under a cell.
    pub fn pick(&self, cx: f64, cy: f64) -> Option<Vec3> {
        let (o, d) = self.ray(cx, cy);
        (d.z < -0.01).then(|| {
            let mut p = o + d.scale(-o.z / d.z);
            p.z = 0.0;
            p
        })
    }

    fn eye_and_ray(&self, p: Vec3) -> Option<(Vec3, Vec3, f64)> {
        let (x, y, _) = self.project(p)?;
        let (o, d) = self.ray(x, y);
        Some((o, d, (p - o).abs()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub ch: char,
    pub fg: [u8; 3],
    pub bg: [u8; 3],
}

fn byte(c: Rgb) -> (u8, u8, u8) {
    let f = |x: f32| (x.clamp(0.0, 1.0).powf(0.80) * 255.0) as u8;
    (f(c[0]), f(c[1]), f(c[2]))
}

/// Everything a picture depends on: the same key gives the same cells.
#[derive(Clone, PartialEq)]
struct Key {
    scene: Scene,
    cam: Camera,
    pic: Picture,
    area: Rect,
}

#[derive(Default)]
pub struct Renderer {
    last: Option<(Key, Vec<Cell>)>,
}

impl Renderer {
    /// Cells of the scene, row by row; kept from the last call when nothing
    /// has moved.
    pub fn cells(&mut self, scene: &Scene, cam: Camera, pic: Picture, area: Rect) -> &[Cell] {
        let key = Key { scene: scene.clone(), cam, pic, area };
        match &mut self.last {
            Some((old, _)) if *old == key => {}
            Some((old, cells)) => {
                let dirty = changed(old, &key);
                render(&key, cells, dirty.as_deref());
                *old = key;
            }
            None => {
                let mut cells = Vec::new();
                render(&key, &mut cells, None);
                self.last = Some((key, cells));
            }
        }
        &self.last.as_ref().unwrap().1
    }
}

/// Which cells may look different: those around balls and cues that moved.
/// None means all of them.
fn changed(old: &Key, new: &Key) -> Option<Vec<bool>> {
    if (old.cam, old.pic, old.area) != (new.cam, new.pic, new.area) || (old.scene.kind, old.scene.length) != (new.scene.kind, new.scene.length) {
        return None;
    }
    let (w, h) = (new.area.width as usize, new.area.height as usize);
    let mut out = vec![false; w * h];
    // everything within `size` metres of `p`
    let mut mark = |p: Vec3, size: f64| -> Option<()> {
        let (x, y, scale) = new.cam.project(p)?;
        let r = scale * size + 1.5;
        let span = |mid: f64, r: f64, n: usize| ((mid - r).max(0.0) as usize).min(n)..((mid + r + 1.0).max(0.0) as usize).min(n);
        for cy in span(y, r / 2.0 + 0.5, h) {
            for cx in span(x, r, w) {
                out[cy * w + cx] = true;
            }
        }
        Some(())
    };
    for (a, b) in [(&old.scene, &new.scene), (&new.scene, &old.scene)] {
        for ball in a.balls.iter().filter(|p| !b.balls.contains(p)) {
            // the ball and its shadow, which runs ahead of a jumping ball
            mark(ball.r, BALL_D * 1.3 + ball.r.z.abs() * 1.6)?;
        }
        if let Some(cue) = a.cue.filter(|_| a.cue != b.cue) {
            for i in 0..=CUE_STEPS {
                let p = cue.tip + cue.dir.scale(CUE_LEN * i as f64 / CUE_STEPS as f64);
                mark(p, 0.045)?;
                mark(v(p.x, p.y, -BALL_D / 2.0), 0.045)?;
            }
        }
    }
    Some(out)
}

const CUE_STEPS: usize = 70;

fn render(k: &Key, out: &mut Vec<Cell>, dirty: Option<&[bool]>) {
    let (cols, rows) = (k.area.width as usize, k.area.height as usize);
    out.resize(cols * rows, Cell { ch: ' ', fg: [0; 3], bg: [0; 3] });
    if out.is_empty() {
        return;
    }
    let cell_at = |i: usize| {
        let (cy, cx) = ((i / cols) as f64, (i % cols) as f64);
        let soft = match k.cam {
            Camera::Top { scale, .. } => 0.4 / scale,
            Camera::Eye { .. } => 0.003,
        };
        let s: [(u8, u8, u8); N] = std::array::from_fn(|n| {
            let x = cx + ((n % SX) as f64 + 0.5) / SX as f64;
            let y = cy + ((n / SX) as f64 + 0.5) / SY as f64;
            let (o, d) = k.cam.ray(x, y);
            byte(k.scene.trace(o, d, soft))
        });
        let (ch, f, b) = match k.pic {
            Picture::Mosaic => mosaic::best(&s),
            Picture::HalfBlocks => ('▀', mean(&s[..N / 2]), mean(&s[N / 2..])),
        };
        Cell { ch, fg: [f.0, f.1, f.2], bg: [b.0, b.1, b.2] }
    };
    // a few balls are done sooner here than threads are started
    if let Some(d) = dirty.filter(|d| d.iter().filter(|&&x| x).count() < 500) {
        for (i, cell) in out.iter_mut().enumerate().filter(|(i, _)| d[*i]) {
            *cell = cell_at(i);
        }
        return;
    }
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    let per = rows.div_ceil(threads * 2).max(1) * cols;
    let bands = std::sync::Mutex::new(out.chunks_mut(per).enumerate());
    let (bands, cell_at) = (&bands, &cell_at);
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(move || {
                loop {
                    let Some((band, chunk)) = bands.lock().unwrap().next() else { break };
                    for (i, cell) in chunk.iter_mut().enumerate() {
                        let i = band * per + i;
                        if dirty.is_none_or(|d| d[i]) {
                            *cell = cell_at(i);
                        }
                    }
                }
            });
        }
    });
}

fn mean(s: &[(u8, u8, u8)]) -> (u8, u8, u8) {
    let f = |g: fn(&(u8, u8, u8)) -> u8| (s.iter().map(|c| g(c) as u32).sum::<u32>() / s.len() as u32) as u8;
    (f(|c| c.0), f(|c| c.1), f(|c| c.2))
}

pub fn blit(cells: &[Cell], area: Rect, buf: &mut Buffer) {
    for (i, c) in cells.iter().enumerate() {
        let (x, y) = (area.x + (i % area.width as usize) as u16, area.y + (i / area.width as usize) as u16);
        if let Some(b) = buf.cell_mut((x, y)) {
            b.reset();
            b.set_char(c.ch).set_fg(rgb(c.fg)).set_bg(rgb(c.bg));
        }
    }
}

pub fn rgb(c: [u8; 3]) -> Color {
    Color::Rgb(c[0], c[1], c[2])
}

/// Thin lines in Braille dots, laid over a finished picture. Dots behind a
/// ball are left out.
pub struct Lines<'a> {
    cam: Camera,
    scene: &'a Scene,
    area: Rect,
    dots: Vec<(u8, [u8; 3])>,
}

impl<'a> Lines<'a> {
    pub fn new(cam: Camera, scene: &'a Scene, area: Rect) -> Lines<'a> {
        Lines { cam, scene, area, dots: vec![(0, [0; 3]); area.width as usize * area.height as usize] }
    }

    fn dot(&mut self, p: Vec3, c: [u8; 3]) {
        const BIT: [[u8; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
        let Some((x, y, _)) = self.cam.project(p) else { return };
        if x < 0.0 || y < 0.0 || x >= self.area.width as f64 || y >= self.area.height as f64 {
            return;
        }
        if self.cam.eye_and_ray(p).is_none_or(|(o, d, far)| self.scene.hidden(o, d, far)) {
            return;
        }
        let i = y as usize * self.area.width as usize + x as usize;
        self.dots[i].0 |= BIT[(x.fract() * 2.0) as usize][(y.fract() * 4.0) as usize];
        self.dots[i].1 = c;
    }

    /// A line on the table; `dash` is the length of dash and gap in metres,
    /// 0 for an unbroken one.
    pub fn line(&mut self, a: Vec3, b: Vec3, dash: f64, c: [u8; 3]) {
        let len = (b - a).abs();
        let n = ((len / 0.004) as usize).clamp(1, 4000);
        for i in 0..=n {
            let t = i as f64 / n as f64;
            if dash <= 0.0 || (t * len / dash).fract() < 0.5 {
                self.dot(a + (b - a).scale(t), c);
            }
        }
    }

    pub fn ring(&mut self, at: Vec3, r: f64, c: [u8; 3]) {
        for i in 0..96 {
            let a = i as f64 / 96.0 * std::f64::consts::TAU;
            self.dot(at + v(a.cos(), a.sin(), 0.0).scale(r), c);
        }
    }

    pub fn finish(self, cells: &[Cell], buf: &mut Buffer) {
        for (i, &(bits, c)) in self.dots.iter().enumerate().filter(|(_, d)| d.0 != 0) {
            let under = &cells[i];
            let (x, y) = (self.area.x + (i % self.area.width as usize) as u16, self.area.y + (i / self.area.width as usize) as u16);
            // the ground the dots stand on: the darker of the cell's colors
            let sum = |c: [u8; 3]| c.iter().map(|&x| x as u32).sum::<u32>();
            let bg = if under.ch == '█' || sum(under.fg) < sum(under.bg) { under.fg } else { under.bg };
            if let Some(b) = buf.cell_mut((x, y)) {
                b.set_char(char::from_u32(0x2800 + bits as u32).unwrap()).set_fg(rgb(c)).set_bg(rgb(bg));
            }
        }
    }
}

/// Half the playing field, for keeping things on the table.
pub fn clamp_to_table(l: f64, p: Vec3) -> Vec3 {
    let (x, y) = ((l / 2.0 - BALL_D) / 2.0, (l - BALL_D) / 2.0);
    let p = v(p.x.clamp(-x, x), p.y.clamp(-y, y), 0.0);
    debug_assert!(table::on_table(l, p));
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cameras_agree_with_themselves() {
        let area = Rect::new(0, 0, 100, 27);
        for cam in [Camera::top(area, 2.1336), Camera::around(area, 2.1336, 0.8, 0.7, 1.5, v(0.2, -0.4, 0.0)), Camera::eye(area, v(0.1, -0.5, 0.0), 0.4, 0.8, 0.3)] {
            for p in [v(0.2, 0.3, 0.0), v(-0.3, 0.8, 0.0), v(0.15, -0.3, 0.0)] {
                let (x, y, _) = cam.project(p).unwrap();
                let q = cam.pick(x, y).unwrap();
                assert!((p - q).abs() < 1e-6, "{cam:?}: {p:?} came back as {q:?}");
            }
        }
    }

    #[test]
    fn redrawing_only_what_moved_gives_the_same_picture() {
        use crate::audio::Audio;
        use crate::table::{Kind, SIZES};
        use crate::ui::{App, Rival, View};
        let area = Rect::new(0, 0, 100, 30);
        std::thread::scope(|sc| {
            for (kind, view) in [(Kind::Eight, View::Above), (Kind::Eight, View::Cue), (Kind::Nine, View::Around), (Kind::Snooker, View::Above), (Kind::Carom, View::Cue)] {
                sc.spawn(move || {
                    let mut app = App::new(Audio::silent(), 11);
                    (app.kind, app.view, app.rival, app.size) = (kind, view, Rival::Watch, 0);
                    assert!(SIZES.len() > app.size);
                    app.start();
                    let (mut a, mut b) = (Buffer::empty(area), Buffer::empty(area));
                    for frame in 0..700 {
                        app.tick(1.0 / 30.0);
                        app.draw(area, &mut a);
                        if frame % 7 == 0 {
                            let kept = std::mem::take(app.renderer());
                            app.draw(area, &mut b);
                            *app.renderer() = kept;
                            let differ: Vec<_> = a.content.iter().zip(&b.content).enumerate().filter(|(_, (x, y))| x != y).take(3).collect();
                            assert!(differ.is_empty(), "{kind:?}, {view:?}, frame {frame}: {differ:?}");
                        }
                    }
                });
            }
        });
    }

    #[test]
    fn the_whole_table_fits_however_it_is_turned() {
        for (w, h) in [(80, 21), (100, 27), (215, 64), (90, 80)] {
            for l in [2.1336, 3.6576] {
                for i in 0..200 {
                    let pitch = 0.25 + 1.2 * (i % 9) as f64 / 8.0;
                    let cam = Camera::around(Rect::new(0, 0, w, h), l, i as f64 * 0.37, pitch, 1.0, ZERO);
                    let (x, y) = (l / 4.0 + FRAME, l / 2.0 + FRAME);
                    let at: Vec<_> = [v(x, y, 0.0), v(-x, y, 0.0), v(x, -y, 0.0), v(-x, -y, 0.0)].iter().map(|&p| cam.project(p).unwrap()).collect();
                    let inside = at.iter().all(|c| c.0 >= 0.0 && c.0 <= w as f64 && c.1 >= 0.0 && c.1 <= h as f64);
                    let wide = at.iter().map(|c| c.0).fold(f64::MIN, f64::max) - at.iter().map(|c| c.0).fold(f64::MAX, f64::min);
                    let high = at.iter().map(|c| c.1).fold(f64::MIN, f64::max) - at.iter().map(|c| c.1).fold(f64::MAX, f64::min);
                    assert!(inside && (wide > w as f64 * 0.9 || high > h as f64 * 0.85), "{w}x{h} turn {i}: {at:?}");
                }
            }
        }
    }

    #[test]
    fn the_table_fits_from_above() {
        for (w, h) in [(80, 21), (100, 27), (200, 57), (60, 50)] {
            let cam = Camera::top(Rect::new(0, 0, w, h), 2.1336);
            for (sx, sy) in [(1.0, 1.0), (-1.0, -1.0)] {
                let p = v(sx * (2.1336 / 4.0 + FRAME), sy * (2.1336 / 2.0 + FRAME), 0.0);
                let (x, y, _) = cam.project(p).unwrap();
                assert!((-0.01..=w as f64 + 0.01).contains(&x) && (-0.01..=h as f64 + 0.01).contains(&y));
            }
        }
    }
}
