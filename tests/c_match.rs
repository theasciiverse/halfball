//! Whole matches played by FooBillard's own C engine (tools/c-check),
//! replayed here: after every shot each ball must lie at the same place, to
//! the last bit, with the same scores, turn and winner. Where the computer
//! player sees a pot, it must aim the same way too.
//!
//! The last bits depend on the C library's exp, so the exact comparison is
//! for Linux on x86-64, where the recordings were made.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use halfball::rng::Rng;
use halfball::rules::{Group, Match, RED};
use halfball::table::{self, Kind};
use halfball::vec::{Vec3, v};
use halfball::{ai, physics};

fn num(s: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(s, 16).unwrap())
}

fn vec3(f: &[&str]) -> Vec3 {
    v(num(f[0]), num(f[1]), num(f[2]))
}

/// Replays one recording; returns shots played and aims compared.
fn replay(name: &str, text: &str) -> (usize, usize) {
    let mut lines = text.lines().map(|l| l.split(' ').collect::<Vec<_>>()).peekable();
    let head = lines.next().unwrap();
    let kind = [Kind::Eight, Kind::Nine, Kind::Carom, Kind::Snooker][head[1].parse::<usize>().unwrap()];
    let mut rng = Rng::new(1);
    let mut w = table::world(kind, head[2].parse().unwrap(), &mut rng);
    w.settle = false;
    let mut m = Match::new(kind, ["a".into(), "b".into()]);
    for b in &mut w.balls {
        let f = lines.next().unwrap();
        b.nr = f[1].parse().unwrap();
        b.r = vec3(&f[2..]);
    }
    let (mut shots, mut aims) = (0, 0);
    while let Some(a) = lines.next() {
        assert_eq!(a[0], "A");
        let s = lines.next().unwrap();
        shots += 1;
        let at = format!("{name}, shot {shots}");
        let (dir, sure) = ai::aim(&w, &m, 0.0, &mut rng);
        if sure {
            aims += 1;
            let c = vec3(&a[1..]);
            let (x, y) = (c.x.atan2(c.y), dir.x.atan2(dir.y));
            assert!((x - y).abs() < 1e-9, "{at}: the computer aims at {y}, in C at {x}");
        }
        let cue = m.player().cue;
        let b = w.ball_mut(cue);
        b.v = vec3(&s[6..]);
        b.w = vec3(&s[9..]);
        let mut steps = 0;
        let mut settled = w.clone();
        settled.settle = true;
        let mut n = 0;
        while settled.step(physics::TIMESTEP) {
            n += 1;
            assert!(n < 6_000, "{at}: a minute and still moving");
        }
        while w.step(physics::TIMESTEP) {
            steps += 1;
            assert!(steps < 1_000_000, "{at}: never stops");
        }
        m.judge(&mut w);
        table::part_balls(&mut w);
        for b in &w.balls {
            let f = lines.next().unwrap();
            assert_eq!((f[0], f[1].parse().unwrap(), f[2] == "1"), ("P", b.nr, b.in_game), "{at}: ball {} in game", b.nr);
            let r = vec3(&f[3..]);
            assert!(!b.in_game || r == b.r, "{at}: ball {} at {:?}, in C {r:?}", b.nr, b.r);
        }
        let f: Vec<i64> = lines.next().unwrap()[1..].iter().map(|n| n.parse().unwrap()).collect();
        assert_eq!(steps, f[0], "{at}: steps");
        for (i, p) in m.players.iter().enumerate() {
            let c = &f[2 + 4 * i..];
            let group = match p.group {
                Group::Any => 0,
                Group::Solids => 1,
                Group::Stripes => 2,
            };
            assert_eq!((p.score as i64, group), (c[0], c[1]), "{at}: player {i} score and group");
            assert_eq!((p.in_hand as i64, p.winner as i64), (c[2], c[3]), "{at}: player {i} in hand, winner");
        }
        assert_eq!(m.turn as i64, f[1], "{at}: turn");
        if kind == Kind::Snooker {
            assert_eq!(if m.to_play == RED { 0 } else { m.to_play as i64 }, f[10], "{at}: to play");
        }
    }
    (shots, aims)
}

#[test]
fn matches_play_out_as_in_c() {
    let dir = std::env::var("HALFBALL_MATCHES").unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data").into());
    let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "match")).collect();
    files.sort();
    assert!(!files.is_empty());
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    let bad = std::sync::Mutex::new(Vec::new());
    let sum = std::sync::Mutex::new((0, 0));
    std::thread::scope(|sc| {
        for t in 0..threads {
            let (files, bad, sum) = (&files, &bad, &sum);
            sc.spawn(move || {
                for p in files.iter().skip(t).step_by(threads) {
                    let name = p.file_name().unwrap().to_string_lossy().into_owned();
                    let text = std::fs::read_to_string(p).unwrap();
                    match std::panic::catch_unwind(|| replay(&name, &text)) {
                        Ok((s, a)) => {
                            let mut sum = sum.lock().unwrap();
                            sum.0 += s;
                            sum.1 += a;
                        }
                        Err(_) => bad.lock().unwrap().push(name),
                    }
                }
            });
        }
    });
    let (shots, aims) = sum.into_inner().unwrap();
    println!("{} matches, {shots} shots, {aims} aims compared", files.len());
    let bad = bad.into_inner().unwrap();
    assert!(bad.is_empty(), "{} of {} matches differ: {bad:?}", bad.len(), files.len());
}
