//! FooBillard's vector maths (`vmath.c`), in double precision.
//!
//! The order of the operations follows the C, so results match it bit for
//! bit; `tools/c-check` compares.
//!
//! Copyright (C) 2001 Florian Berger
//! Copyright (C) 2010 - 2013 Holger Schaekel
//! Rust port (C) 2026 David and the Asciiverse contributors
//! GNU General Public License version 2.

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

pub const ZERO: Vec3 = v(0.0, 0.0, 0.0);
pub const EZ: Vec3 = v(0.0, 0.0, 1.0);

pub const fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3 { x, y, z }
}

impl std::ops::Add for Vec3 {
    type Output = Vec3;
    fn add(self, o: Vec3) -> Vec3 {
        v(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl std::ops::Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, o: Vec3) -> Vec3 {
        v(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl Vec3 {
    pub fn scale(self, k: f64) -> Vec3 {
        v(self.x * k, self.y * k, self.z * k)
    }
    pub fn dot(self, o: Vec3) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: Vec3) -> Vec3 {
        v(self.y * o.z - o.y * self.z, self.z * o.x - o.z * self.x, self.x * o.y - o.x * self.y)
    }
    pub fn abs_sq(self) -> f64 {
        self.dot(self)
    }
    pub fn abs(self) -> f64 {
        self.abs_sq().sqrt()
    }
    pub fn unit(self) -> Vec3 {
        let l = self.abs();
        if l > 1.0e-50 { v(self.x / l, self.y / l, self.z / l) } else { ZERO }
    }
    /// The part of this vector along `o` (all of it when `o` is zero, as in C).
    pub fn proj(self, o: Vec3) -> Vec3 {
        let l = o.abs_sq();
        if l > 0.0 { o.scale(self.dot(o) / l) } else { self }
    }
    /// The part of this vector across `o`.
    pub fn ncomp(self, o: Vec3) -> Vec3 {
        self - self.proj(o)
    }
    /// Angle between two vectors, 0 to pi.
    pub fn angle(self, o: Vec3) -> f64 {
        self.unit().dot(o.unit()).acos()
    }
    /// Distance of this point from the line through `a` and `b`.
    pub fn line_dist(self, a: Vec3, b: Vec3) -> f64 {
        (self - a).ncomp(b - a).abs()
    }
    /// Turned around the z axis by `a`.
    pub fn turn_z(self, a: f64) -> Vec3 {
        let mut r = [self];
        rot_ax(v(0.0, 0.0, a).unit(), &mut r, v(0.0, 0.0, a).abs());
        r[0]
    }
}

/// Turn vectors around an axis by `phi`.
pub fn rot_ax(ax: Vec3, vs: &mut [Vec3], phi: f64) {
    if phi == 0.0 || ax.abs() <= 0.0 {
        return;
    }
    let bz = ax.unit();
    let (x, y, z) = (bz.x.abs(), bz.y.abs(), bz.z.abs());
    let mut nax = ZERO;
    if x <= y && x <= z {
        nax = v(1.0, 0.0, 0.0);
    }
    if y <= z && y <= x {
        nax = v(0.0, 1.0, 0.0);
    }
    if z <= x && z <= y {
        nax = v(0.0, 0.0, 1.0);
    }
    let bx = (nax - bz.scale(nax.dot(bz))).unit();
    let by = bz.cross(bx);
    let (s, c) = (phi.sin(), phi.cos());
    for p in vs {
        let d = v(p.dot(bx), p.dot(by), p.dot(bz));
        let e = v(d.x * c - d.y * s, d.y * c + d.x * s, d.z);
        *p = v(
            e.x * bx.x + e.y * by.x + e.z * bz.x,
            e.x * bx.y + e.y * by.y + e.z * bz.y,
            e.x * bx.z + e.y * by.z + e.z * bz.z,
        );
    }
}
