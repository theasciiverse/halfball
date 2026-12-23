use halfball::audio::Audio;
use halfball::game::{Level, Phase};
use halfball::table::{Kind, SIZES};
use halfball::ui::{App, Rival, Screen, View};
use halfball::view::Picture;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::crossterm::execute;
use ratatui::layout::Rect;
use ratatui::style::Color;
use std::io::{self, Write};
use std::time::{Duration, Instant, SystemTime};

const SNAPSHOT_EVERY: Duration = Duration::from_secs(1);

const HELP: &str = "halfball [--game G] [--cpu L | --two | --watch] [--table F] [options]

Billiards in the terminal: 8-ball, 9-ball, carom and snooker, with
FooBillard's physics, rules and computer player.

  --game G    8-ball, 9-ball, carom or snooker; starts right away
  --cpu L     play the computer: easy, normal or hard
  --two       two players at one keyboard
  --watch     two computers play
  --table F   table size in feet: 7, 8, 9 or 12
  --cue       look down the cue instead of from above
  --around    look at the whole table at an angle, and turn it
  --half      draw with half blocks, for fonts without sextants and wedges
  --demo      the computers play game after game, in all views
  --mute      no sound
  --fps N     draw at most N pictures a second (5 to 60), for slow connections
  --seed N    fixed random seed

Keys are listed in the game under How to play (or ?).
Logging: RUST_LOG=debug halfball 2>halfball.log
";

fn fail(s: &str) -> ! {
    eprintln!("{s}");
    std::process::exit(2);
}

fn main() -> io::Result<()> {
    env_logger::init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    let after = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1)).cloned();
    if has("--help") || has("-h") {
        print!("{HELP}");
        return Ok(());
    }
    if has("--version") || has("-V") {
        println!("halfball {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let seed = after("--seed")
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64));
    let still = after("--still");
    let audio = if still.is_some() { Audio::silent() } else { Audio::new(has("--mute")) };
    log::info!("start version {} seed {seed} args {args:?}", env!("CARGO_PKG_VERSION"));
    let mut app = App::new(audio, seed);
    if let Some(k) = after("--game") {
        app.kind = Kind::parse(&k).unwrap_or_else(|| fail("--game takes 8-ball, 9-ball, carom or snooker"));
    }
    if let Some(l) = after("--cpu") {
        app.rival = Rival::Cpu(Level::parse(&l).unwrap_or_else(|| fail("--cpu takes easy, normal or hard")));
    }
    if has("--two") {
        app.rival = Rival::Friend;
    }
    if has("--watch") || has("--demo") {
        app.rival = Rival::Watch;
    }
    if let Some(f) = after("--table") {
        app.size = SIZES.iter().position(|s| s.0.trim_end_matches(" ft") == f).unwrap_or_else(|| fail("--table takes 7, 8, 9 or 12"));
    }
    if has("--cue") {
        app.view = View::Cue;
    }
    if has("--around") {
        app.view = View::Around;
    }
    app.demo = has("--demo");
    if has("--half") {
        app.picture = Picture::HalfBlocks;
    }
    if ["--game", "--cpu", "--two", "--watch", "--demo"].iter().any(|f| has(f)) {
        app.start();
    }
    if let Some(path) = still {
        let size = after("--size").unwrap_or("100x30".into());
        let (w, h) = size.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))).unwrap_or_else(|| fail("--size takes WxH"));
        let at: f64 = after("--at").and_then(|v| v.parse().ok()).unwrap_or(0.0);
        return still_frame(app, &path, Rect::new(0, 0, w, h), at, &after("--keys").unwrap_or_default());
    }

    let fps: f64 = match after("--fps") {
        Some(v) => v.parse().ok().filter(|f| (5.0..=60.0).contains(f)).unwrap_or_else(|| fail("--fps takes a number from 5 to 60")),
        None => 60.0,
    };
    let mut terminal = ratatui::init();
    execute!(io::stdout(), EnableMouseCapture)?;
    let size = terminal.size()?;
    log::info!("terminal {}x{}", size.width, size.height);
    let mut pads = Pads::new();
    let result = run(&mut terminal, &mut app, &mut pads, Duration::from_secs_f64(1.0 / fps));
    let _ = execute!(io::stdout(), DisableMouseCapture);
    ratatui::restore();
    result
}

fn run(terminal: &mut ratatui::DefaultTerminal, app: &mut App, pads: &mut Pads, frame: Duration) -> io::Result<()> {
    let mut last = Instant::now();
    let mut snapshot = Instant::now();
    let mut area = Rect::default();
    loop {
        let began = Instant::now();
        terminal.draw(|f| {
            area = f.area();
            app.draw(area, f.buffer_mut())
        })?;
        let drew = began.elapsed();
        let deadline = began + frame;
        // at least one look at the input, however long drawing took
        loop {
            let wait = deadline.saturating_duration_since(Instant::now());
            if !event::poll(wait)? {
                break;
            }
            match event::read()? {
                Event::Key(k) => {
                    log::debug!("key {:?} {:?} {:?}", k.code, k.kind, k.modifiers);
                    key(app, k);
                }
                Event::Mouse(m) => mouse(app, area, m),
                Event::Resize(w, h) => log::info!("resize {w}x{h}"),
                _ => {}
            }
            if app.quit || Instant::now() >= deadline {
                break;
            }
        }
        let now = Instant::now();
        let dt = now.duration_since(last).as_secs_f64().min(0.25);
        last = now;
        pads.poll(app, dt);
        if app.quit {
            return Ok(());
        }
        app.tick(dt);
        if snapshot.elapsed() >= SNAPSHOT_EVERY {
            snapshot = Instant::now();
            let g = app.game.as_ref().map(|g| g.snapshot()).unwrap_or_default();
            log::debug!("snapshot {:?} drawn in {drew:?} {g}", app.screen);
        }
    }
}

fn key(app: &mut App, k: KeyEvent) {
    if k.kind == KeyEventKind::Release {
        return;
    }
    let ch = match k.code {
        KeyCode::Char(c) => c.to_ascii_lowercase(),
        _ => '\0',
    };
    if ch == 'c' && k.modifiers.contains(KeyModifiers::CONTROL) {
        app.quit = true;
        return;
    }
    let fine = k.modifiers.contains(KeyModifiers::SHIFT);
    match (k.code, ch) {
        (KeyCode::Esc, _) => return app.back(),
        (_, 'm') => app.audio.muted = !app.audio.muted,
        (_, 'p') => app.picture = if app.picture == Picture::Mosaic { Picture::HalfBlocks } else { Picture::Mosaic },
        _ => {}
    }
    match app.screen {
        Screen::Help => {
            if matches!(k.code, KeyCode::Enter) || matches!(ch, ' ' | 'q' | '?') {
                app.back();
            }
        }
        Screen::Menu => match (k.code, ch) {
            (KeyCode::Up, _) | (_, 'w' | 'k') => app.menu_move(-1),
            (KeyCode::Down, _) | (_, 's' | 'j') => app.menu_move(1),
            (KeyCode::Left, _) | (_, 'a' | 'h') => app.menu_change(-1),
            (KeyCode::Right, _) | (_, 'd' | 'l') => app.menu_change(1),
            (KeyCode::Enter, _) | (_, ' ') => app.menu_pick(),
            (_, 'q') => app.quit = true,
            (_, '?') => app.help(),
            _ => {}
        },
        Screen::Table => {
            const SPIN: f64 = 0.0015;
            const TILT: f64 = 3.0;
            match (k.code, ch) {
                (KeyCode::Left, _) => app.steer(-1.0, 0.0, fine),
                (KeyCode::Right, _) => app.steer(1.0, 0.0, fine),
                (KeyCode::Up, _) => app.steer(0.0, -1.0, fine),
                (KeyCode::Down, _) => app.steer(0.0, 1.0, fine),
                (_, ',' | '<') => app.steer(-1.0, 0.0, true),
                (_, '.' | '>') => app.steer(1.0, 0.0, true),
                (KeyCode::PageUp, _) => app.raise(0.08),
                (KeyCode::PageDown, _) => app.raise(-0.08),
                (_, '+' | '=') => app.zoom(-0.1),
                (_, '-') => app.zoom(0.1),
                (_, 'v') => app.next_view(),
                (_, 'q') => app.turn_table(-0.08, 0.0),
                (_, 'e') => app.turn_table(0.08, 0.0),
                (_, 'g') => app.guide = (app.guide + 2) % 3,
                (_, '?') => app.help(),
                _ => {
                    let over = app.game.as_ref().is_some_and(|g| g.phase == Phase::Over);
                    if over && (k.code == KeyCode::Enter || ch == ' ') {
                        return app.start();
                    }
                    let Some(g) = &mut app.game else { return };
                    match (k.code, ch) {
                        (KeyCode::Enter, _) | (_, ' ') if k.kind == KeyEventKind::Press => g.act(),
                        (_, 'w') => g.add_spin(0.0, SPIN),
                        (_, 's') => g.add_spin(0.0, -SPIN),
                        (_, 'a') => g.add_spin(-SPIN, 0.0),
                        (_, 'd') => g.add_spin(SPIN, 0.0),
                        (_, 'x') => {
                            let s = g.spin;
                            g.add_spin(-s.0, -s.1);
                        }
                        (_, ']') => g.add_slope(TILT),
                        (_, '[') => g.add_slope(-TILT),
                        (_, 'h') => g.hint(),
                        (_, 'b') => g.pick_up(),
                        (_, 'f') => g.fast = !g.fast,
                        _ => {}
                    }
                }
            }
        }
    }
}

fn mouse(app: &mut App, area: Rect, m: MouseEvent) {
    match m.kind {
        MouseEventKind::Moved | MouseEventKind::Drag(_) => log::trace!("mouse {:?} {},{}", m.kind, m.column, m.row),
        _ => log::debug!("mouse {:?} {},{}", m.kind, m.column, m.row),
    }
    let (x, y) = (m.column, m.row);
    match (app.screen, m.kind) {
        (Screen::Menu, MouseEventKind::Moved) => {
            app.menu_at(area, x, y);
        }
        (Screen::Menu, MouseEventKind::Down(MouseButton::Left)) => {
            if app.menu_at(area, x, y) {
                app.menu_pick();
            }
        }
        (Screen::Help, MouseEventKind::Down(_)) => app.back(),
        (Screen::Table, MouseEventKind::Moved) => app.point(area, x, y),
        (Screen::Table, MouseEventKind::Down(MouseButton::Left)) => {
            if app.game.as_ref().is_some_and(|g| g.phase == Phase::Over) {
                app.start();
            } else {
                app.press(area, x, y);
            }
        }
        (Screen::Table, MouseEventKind::Drag(MouseButton::Left)) => app.drag(x, y),
        (Screen::Table, MouseEventKind::Up(MouseButton::Left)) => app.release(x, y),
        (Screen::Table, MouseEventKind::Down(MouseButton::Right)) => app.grab(x, y),
        (Screen::Table, MouseEventKind::Drag(MouseButton::Right)) => app.haul(x, y),
        (Screen::Table, MouseEventKind::ScrollUp) => app.steer(0.0, -1.0, false),
        (Screen::Table, MouseEventKind::ScrollDown) => app.steer(0.0, 1.0, false),
        _ => {}
    }
}

/// Gamepads: left stick aims (or moves the ball in hand), d-pad turns finely
/// and sets the power, right stick sets the spin, A shoots, X hints, Y
/// changes the view, B goes back.
struct Pads {
    #[cfg(feature = "gamepad")]
    gilrs: Option<gilrs::Gilrs>,
}

impl Pads {
    fn new() -> Pads {
        #[cfg(feature = "gamepad")]
        {
            let gilrs = gilrs::Gilrs::new().map_err(|e| log::warn!("no gamepads: {e}")).ok();
            Pads { gilrs }
        }
        #[cfg(not(feature = "gamepad"))]
        Pads {}
    }

    #[cfg(not(feature = "gamepad"))]
    fn poll(&mut self, _app: &mut App, _dt: f64) {}

    #[cfg(feature = "gamepad")]
    fn poll(&mut self, app: &mut App, dt: f64) {
        use gilrs::{Axis, Button, EventType};
        let Some(g) = &mut self.gilrs else { return };
        let mut pressed = Vec::new();
        while let Some(ev) = g.next_event() {
            match ev.event {
                EventType::Connected => log::info!("gamepad connected: {}", g.gamepad(ev.id).name()),
                EventType::Disconnected => log::info!("gamepad disconnected"),
                // gilrs also reports 3D mice and tablet key pads; only trust
                // what SDL knows as a gamepad
                EventType::ButtonPressed(b, _) if g.gamepad(ev.id).mapping_source() == gilrs::MappingSource::SdlMappings => {
                    log::debug!("pad button {b:?}");
                    pressed.push(b);
                }
                _ => {}
            }
        }
        for b in pressed {
            let code = match (app.screen, b) {
                (_, Button::DPadUp) => KeyCode::Up,
                (_, Button::DPadDown) => KeyCode::Down,
                (Screen::Table, Button::DPadLeft) => KeyCode::Char(','),
                (Screen::Table, Button::DPadRight) => KeyCode::Char('.'),
                (_, Button::DPadLeft) => KeyCode::Left,
                (_, Button::DPadRight) => KeyCode::Right,
                (_, Button::South) => KeyCode::Enter,
                (_, Button::East | Button::Start) => KeyCode::Esc,
                (_, Button::West) => KeyCode::Char('h'),
                (_, Button::North) => KeyCode::Char('v'),
                (_, Button::RightTrigger) => KeyCode::Char('f'),
                (_, Button::LeftTrigger) => KeyCode::Char('b'),
                _ => continue,
            };
            key(app, KeyEvent::new(code, KeyModifiers::NONE));
        }
        if app.screen != Screen::Table {
            return;
        }
        let Some((_, pad)) = g.gamepads().find(|(_, p)| p.mapping_source() == gilrs::MappingSource::SdlMappings) else { return };
        let axis = |a| {
            let x = pad.value(a) as f64;
            if x.abs() < 0.18 { 0.0 } else { x * x.abs() }
        };
        let (lx, ly, rx, ry) = (axis(Axis::LeftStickX), axis(Axis::LeftStickY), axis(Axis::RightStickX), axis(Axis::RightStickY));
        let by = app.across(lx, ly);
        let Some(game) = &mut app.game else { return };
        if game.phase == Phase::Place && (lx, ly) != (0.0, 0.0) {
            let to = game.cue_pos() + by.scale(0.5 * dt);
            game.place(to);
        } else {
            game.turn_cue(lx * 1.4 * dt);
            game.add_power(ly * 0.8 * dt);
            game.add_spin(rx * 0.03 * dt, ry * 0.03 * dt);
        }
    }
}

/// `--still FILE [--size WxH] [--at SECONDS] [--keys KEYS]`: one frame as a
/// PPM picture drawn the way a terminal draws the cells, and FILE.txt with
/// the words on it, for looking at the game without a terminal.
fn still_frame(mut app: App, path: &str, area: Rect, at: f64, keys: &str) -> io::Result<()> {
    for c in keys.chars() {
        let code = match c {
            '<' => KeyCode::Left,
            '>' => KeyCode::Right,
            '^' => KeyCode::Up,
            '_' => KeyCode::Down,
            '~' => KeyCode::Esc,
            c => KeyCode::Char(c),
        };
        key(&mut app, KeyEvent::new(code, KeyModifiers::NONE));
        app.tick(0.2);
    }
    for _ in 0..(at * 60.0) as usize {
        app.tick(1.0 / 60.0);
    }
    let mut buf = Buffer::empty(area);
    let t = Instant::now();
    app.draw(area, &mut buf);
    eprintln!("drawn in {:?}", t.elapsed());
    const CW: usize = 10;
    const CH: usize = 20;
    let (w, h) = (area.width as usize * CW, area.height as usize * CH);
    let mut px = vec![0u8; w * h * 3];
    let mut words = String::new();
    let rgb = |c: Color, or: [u8; 3]| if let Color::Rgb(r, g, b) = c { [r, g, b] } else { or };
    for cy in 0..area.height {
        for cx in 0..area.width {
            let c = &buf[(cx, cy)];
            let ch = c.symbol().chars().next().unwrap_or(' ');
            let (fg, bg) = (rgb(c.fg, [200; 3]), rgb(c.bg, [0; 3]));
            let braille = ('\u{2800}'..='\u{28FF}').contains(&ch);
            if !braille && ch != ' ' && !('\u{2580}'..='\u{259F}').contains(&ch) && !('\u{1FB00}'..='\u{1FB6F}').contains(&ch) {
                words += &format!("{cx} {cy} {ch} {} {} {}\n", fg[0], fg[1], fg[2]);
            }
            for y in 0..CH {
                for x in 0..CW {
                    let (u, v) = ((x as f64 + 0.5) / CW as f64, (y as f64 + 0.5) / CH as f64);
                    let on = if braille {
                        let (dx, dy) = ((u * 2.0) as usize, (v * 4.0) as usize);
                        let bit = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]][dx][dy];
                        let near = ((u * 2.0).fract() - 0.5).hypot((v * 4.0).fract() - 0.5) < 0.38;
                        near && (ch as u32 - 0x2800) & bit != 0
                    } else {
                        halfball::mosaic::covers(ch, u, v)
                    };
                    let i = ((cy as usize * CH + y) * w + cx as usize * CW + x) * 3;
                    px[i..i + 3].copy_from_slice(&if on { fg } else { bg });
                }
            }
        }
    }
    let mut f = std::fs::File::create(path)?;
    write!(f, "P6\n{w} {h}\n255\n")?;
    f.write_all(&px)?;
    std::fs::write(format!("{path}.txt"), words)
}
