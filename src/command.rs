//! Deviation (mod): commands, typed in a level (`/` opens the console) or run by a scene file's
//! `[[trigger]]`s when Buzz comes to them (docs/modding-levels.md).
//!
//! - `tp x y z`: puts Buzz there, in level units (+Y down), as the editor shows them; `~` is
//!   where he is, `~-200` is 200 less.
//! - `get [health|lives|position|coins|time]`: says what it is; without a word, all of them.
//! - `set health n`, `set lives n`.
//! - `set slide speed n`: how fast slides go from now on, 1 to 3 times the usual.
//! - `play <object>`: a moving object of the level's `.glb` plays its animation once.
//! - `say <text>`
//! - `help`

use glam::Vec3;

use crate::custom::Moving;
use crate::game::{PLAYER_HEIGHT, Player};
use crate::scenefile::Trigger;

/// The furthest from the middle a command puts him, level units.
const FURTHEST: f32 = 1_000_000.0;
/// How long a line stays on the screen, in ticks.
const SHOWN: i32 = 300;
/// The lines on the screen at once, and the characters that fit across it.
const LINES: usize = 6;
const ACROSS: usize = 38;

const HELP: &str = "tp x y z, get health, set health 14, set lives 5, play object, say text";

/// A coordinate: a place, or so far from where he is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum To {
    At(f32),
    By(f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Health,
    Lives,
    Position,
    Coins,
    Time,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Tp([To; 3]),
    Get(Vec<What>),
    SetHealth(i32),
    SetLives(i32),
    SetSlideSpeed(f32),
    Play(String),
    Say(String),
    Help,
}

/// What commands act on.
pub struct Scope<'a> {
    pub player: &'a mut Player,
    pub moving: &'a mut [Moving],
    pub coins: i32,
    /// Ticks since the level began.
    pub ticks: u64,
}

impl Command {
    /// With or without a `/` before it.
    pub fn parse(line: &str) -> Result<Command, String> {
        let line = line.trim();
        let line = line.strip_prefix('/').unwrap_or(line).trim();
        let (verb, rest) = line.split_once(char::is_whitespace).map_or((line, ""), |(v, r)| (v, r.trim()));
        // Words that say what's meant anyway: `tp player position level x y z`.
        let words: Vec<String> = rest.replace(',', " ").split_whitespace().map(str::to_ascii_lowercase).filter(|w| !matches!(w.as_str(), "player" | "buzz" | "level" | "info" | "to")).collect();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let whole = |what: &str, lo: i32, hi: i32| match words[..] {
            [_, n] => n.parse().ok().filter(|n| (lo..=hi).contains(n)).ok_or_else(|| format!("{what} is a number from {lo} to {hi}")),
            _ => Err(format!("set {what} wants a number")),
        };
        match verb.to_ascii_lowercase().as_str() {
            "tp" => {
                let to = words.iter().filter(|w| **w != "position").map(|w| {
                    let (by, n) = w.strip_prefix('~').map_or((false, *w), |n| (true, n));
                    let v = if by && n.is_empty() { Some(0.0) } else { n.parse().ok() };
                    v.filter(|v: &f32| v.abs() <= FURTHEST).map(|v| if by { To::By(v) } else { To::At(v) })
                });
                let to: Option<Vec<To>> = to.collect();
                to.and_then(|t| t.try_into().ok()).map(Command::Tp).ok_or_else(|| "tp wants three numbers: tp x y z".into())
            }
            "get" => match words[..] {
                [] => Ok(Command::Get(vec![What::Health, What::Lives, What::Position, What::Coins, What::Time])),
                ["health"] => Ok(Command::Get(vec![What::Health])),
                ["lives"] => Ok(Command::Get(vec![What::Lives])),
                ["position"] => Ok(Command::Get(vec![What::Position])),
                ["coins"] => Ok(Command::Get(vec![What::Coins])),
                ["time"] => Ok(Command::Get(vec![What::Time])),
                _ => Err("get health, lives, position, coins or time".into()),
            },
            "set" => match words.first() {
                Some(&"health") => whole("health", 1, 14).map(Command::SetHealth),
                Some(&"lives") => whole("lives", 0, 99).map(Command::SetLives),
                Some(&"slide") => match words[1..] {
                    ["speed", n] => n.parse().ok().filter(|n| (1.0..=3.0).contains(n)).map(Command::SetSlideSpeed).ok_or_else(|| "slide speed is a number from 1 to 3".into()),
                    _ => Err("set slide speed wants a number".into()),
                },
                _ => Err("set health, set lives or set slide speed, and a number".into()),
            },
            "play" if !rest.is_empty() => Ok(Command::Play(rest.to_owned())),
            "play" => Err("play wants the name of a moving object".into()),
            "say" => Ok(Command::Say(rest.to_owned())),
            "help" => Ok(Command::Help),
            v => Err(format!("no command {v}, try help")),
        }
    }

    /// Does it; what there is to say about it.
    pub fn run(&self, s: &mut Scope) -> Result<String, String> {
        let p = &mut *s.player;
        Ok(match self {
            Command::Tp(to) => {
                if p.health < 0 {
                    return Err("not now".into());
                }
                let mut at = p.pos.to_array();
                for (v, to) in at.iter_mut().zip(to) {
                    *v = match to {
                        To::At(n) => *n,
                        To::By(n) => *v + n,
                    }
                    .clamp(-FURTHEST, FURTHEST);
                }
                p.teleport(at.into());
                format!("moved to {}", place(p.pos))
            }
            Command::Get(what) => {
                let one = |w: &What| match w {
                    What::Health => format!("health {}", p.health.max(0)),
                    What::Lives => format!("lives {}", p.lives),
                    What::Position => format!("position {}", place(p.pos)),
                    What::Coins => format!("coins {}", s.coins),
                    What::Time => format!("time {}", crate::custom::clock(s.ticks as i32).replace(':', ".")),
                };
                what.iter().map(one).collect::<Vec<_>>().join(", ")
            }
            Command::SetHealth(_) if p.health < 0 => return Err("not now".into()),
            Command::SetHealth(n) => {
                p.health = *n;
                format!("health {n}")
            }
            Command::SetLives(n) => {
                p.lives = *n;
                format!("lives {n}")
            }
            Command::SetSlideSpeed(n) => {
                p.slide_speed = *n;
                format!("slide speed {n}")
            }
            Command::Play(name) => {
                let mut found = false;
                for m in s.moving.iter_mut().filter(|m| m.called(name)) {
                    m.play();
                    found = true;
                }
                if !found {
                    return Err(format!("nothing that moves is called {name}"));
                }
                format!("playing {name}")
            }
            Command::Say(text) => text.clone(),
            Command::Help => HELP.into(),
        })
    }

    /// Its result is worth telling the player when a trigger ran it.
    fn speaks(&self) -> bool {
        matches!(self, Command::Say(_) | Command::Get(_) | Command::Help)
    }
}

fn place(p: Vec3) -> String {
    let [x, y, z] = p.to_array().map(|v| v.round() as i32);
    format!("{x} {y} {z}")
}

/// What's wrong with these triggers, in a level where `moving` can be played.
pub fn problems(triggers: &[Trigger], moving: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    for (i, t) in triggers.iter().enumerate() {
        for line in t.lines() {
            match Command::parse(line) {
                Err(e) => out.push(format!("trigger {i}: \"{line}\": {e}")),
                Ok(Command::Play(name)) if !moving.iter().any(|m| m.trim().eq_ignore_ascii_case(&name)) => out.push(format!("trigger {i}: \"{line}\": nothing that moves is called {name}")),
                Ok(_) => {}
            }
        }
    }
    out
}

/// A level's triggers, being played.
#[derive(Debug, Clone, Default)]
pub struct Triggers {
    pub list: Vec<Trigger>,
    /// Each one's commands, but those that make no sense.
    commands: Vec<Vec<Command>>,
    /// Buzz is in it.
    inside: Vec<bool>,
    done: Vec<bool>,
}

impl Triggers {
    pub fn new(list: Vec<Trigger>) -> Triggers {
        let commands = list.iter().map(|t| t.lines().filter_map(|l| Command::parse(l).ok()).collect()).collect();
        Triggers { commands, inside: vec![false; list.len()], done: vec![false; list.len()], list }
    }

    /// Does one of them play `m`? It then waits for that.
    pub fn plays(&self, m: &Moving) -> bool {
        self.commands.iter().flatten().any(|c| matches!(c, Command::Play(name) if m.called(name)))
    }

    fn holds(t: &Trigger, p: &Player) -> bool {
        (p.pos - Vec3::Y * PLAYER_HEIGHT / 2.0).distance(t.pos.into()) < t.radius.max(1.0) + PLAYER_HEIGHT / 2.0
    }

    /// Runs those Buzz has just come to.
    pub fn tick(&mut self, s: &mut Scope, console: &mut Console) {
        if s.player.health < 0 {
            return;
        }
        let mut fresh = Vec::new();
        for (i, t) in self.list.iter().enumerate() {
            let now = Triggers::holds(t, s.player);
            if now && !std::mem::replace(&mut self.inside[i], now) && !(t.once && self.done[i]) {
                fresh.push(i);
            }
            self.inside[i] = now;
        }
        for &i in &fresh {
            self.done[i] = true;
            for c in &self.commands[i] {
                match c.run(s) {
                    Ok(text) if c.speaks() => console.say(&text),
                    Ok(_) => {}
                    Err(e) => console.say(&e),
                }
            }
        }
        // Put down in another one, he hasn't come to it: two that lead to each other would never
        // let him go.
        if !fresh.is_empty() {
            for (t, inside) in self.list.iter().zip(&mut self.inside) {
                *inside = Triggers::holds(t, s.player);
            }
        }
    }
}

/// Where commands are typed, and what they say.
#[derive(Debug, Clone, Default)]
pub struct Console {
    line: Option<String>,
    /// The last one entered.
    last: String,
    /// Entered, for the next tick to run.
    entered: Vec<String>,
    /// What's on the screen, and how many ticks longer.
    said: Vec<(String, i32)>,
}

impl Console {
    pub fn is_open(&self) -> bool {
        self.line.is_some()
    }

    pub fn open(&mut self) {
        self.line = Some(String::new());
    }

    pub fn close(&mut self) {
        self.line = None;
    }

    pub fn typed(&mut self, text: &str) {
        if let Some(l) = &mut self.line {
            l.extend(text.chars().filter(|c| !c.is_control()));
        }
    }

    pub fn back(&mut self) {
        if let Some(l) = &mut self.line {
            l.pop();
        }
    }

    /// The last command again, to change or enter.
    pub fn last(&mut self) {
        if self.line.is_some() {
            self.line = Some(self.last.clone());
        }
    }

    pub fn enter(&mut self) {
        if let Some(l) = self.line.take().filter(|l| !l.trim().is_empty()) {
            self.last = l.clone();
            self.entered.push(l);
        }
    }

    /// Shows `text`, in as many lines as it takes.
    pub fn say(&mut self, text: &str) {
        println!("{text}");
        let mut line = String::new();
        for word in text.split_whitespace() {
            if !line.is_empty() && line.len() + 1 + word.len() > ACROSS {
                self.said.push((std::mem::take(&mut line), SHOWN));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line += word;
        }
        self.said.push((line, SHOWN));
        let over = self.said.len().saturating_sub(LINES);
        self.said.drain(..over);
    }

    /// Runs what was entered; `ticks` game ticks have gone by.
    pub fn tick(&mut self, s: &mut Scope, ticks: u32) {
        self.said.iter_mut().for_each(|l| l.1 -= ticks as i32);
        self.said.retain(|l| l.1 > 0);
        for line in std::mem::take(&mut self.entered) {
            match Command::parse(&line).and_then(|c| c.run(s)) {
                Ok(text) | Err(text) => self.say(&text),
            }
        }
    }

    /// The screen's lines, the one being typed last.
    pub fn text(&self) -> Vec<String> {
        let typing = self.line.iter().map(|l| {
            let n = l.chars().count();
            format!("> {}", l.chars().skip(n.saturating_sub(ACROSS - 2)).collect::<String>())
        });
        self.said.iter().map(|l| l.0.clone()).chain(typing).map(|l| l.chars().map(drawable).collect()).collect()
    }
}

/// The game's font: small letters, digits and a few signs. A gap for anything else.
fn drawable(c: char) -> char {
    match c.to_ascii_lowercase() {
        '_' => '-',
        c @ ('a'..='z' | '0'..='9' | '!' | '\'' | '*' | ',' | '-' | '.' | '>' | '?') => c,
        _ => ' ',
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enter(c: &mut Console, p: &mut Player, line: &str) -> String {
        c.open();
        c.typed(line);
        c.enter();
        c.tick(&mut Scope { player: p, moving: &mut [], coins: 3, ticks: 90 }, 1);
        c.text().pop().unwrap()
    }

    #[test]
    fn commands_are_read_the_long_way_and_the_short() {
        let want = Command::Tp([To::At(1.0), To::By(-200.0), To::By(0.0)]);
        for line in ["tp 1 ~-200 ~", "/tp 1, ~-200, ~", "/TP player position level 1 ~-200 ~"] {
            assert_eq!(Command::parse(line), Ok(want.clone()), "{line}");
        }
        assert_eq!(Command::parse("/get info health player"), Ok(Command::Get(vec![What::Health])));
        assert_eq!(Command::parse("play Big Door"), Ok(Command::Play("Big Door".into())));
        for line in ["tp 1 2", "tp 1 2 x", "tp 1 2 nan", "tp 1 2 inf", "tp 1 2 1e30", "get hat", "set health 0", "set health", "set slide speed 9", "set slide", "play", "fly", ""] {
            assert!(Command::parse(line).is_err(), "{line}");
        }
    }

    #[test]
    fn the_console_does_what_is_typed() {
        let (mut c, mut p) = (Console::default(), Player::new(Vec3::new(10.0, 20.0, 30.0)));
        assert_eq!(enter(&mut c, &mut p, "/tp 100 ~-50 ~"), "moved to 100 -30 30");
        assert_eq!((p.pos, p.vel), (Vec3::new(100.0, -30.0, 30.0), [0; 3]));
        assert_eq!(enter(&mut c, &mut p, "set health 5"), "health 5");
        assert_eq!(enter(&mut c, &mut p, "get health"), "health 5");
        assert_eq!((enter(&mut c, &mut p, "set slide speed 1.5"), p.slide_speed), ("slide speed 1.5".into(), 1.5));
        assert_eq!(enter(&mut c, &mut p, "get coins"), "coins 3");
        assert_eq!(enter(&mut c, &mut p, "get time"), "time 0.01.50");
        assert!(enter(&mut c, &mut p, "play door").contains("nothing"));
        c.open();
        c.last();
        c.back();
        assert_eq!(c.text().last().unwrap(), "> play doo");
        c.typed("/R_é");
        assert_eq!(c.text().last().unwrap(), "> play doo r- ", "only what the font has");
        c.close();
        assert!(enter(&mut c, &mut p, "help").len() <= ACROSS);
        c.tick(&mut Scope { player: &mut p, moving: &mut [], coins: 0, ticks: 0 }, SHOWN as u32);
        assert!(c.text().is_empty());
    }

    #[test]
    fn triggers_run_when_buzz_comes_to_them() {
        let run = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let there = Trigger { run: run(&["tp 5000 0 0", "say hello"]), ..Trigger::at([0.0; 3]) };
        let back = Trigger { run: run(&["tp 0 0 0"]), ..Trigger::at([5000.0, 0.0, 0.0]) };
        let once = Trigger { once: true, run: run(&["set health 3"]), ..Trigger::at([20000.0, 0.0, 0.0]) };
        let mut t = Triggers::new(vec![there, back, once]);
        let (mut c, mut p) = (Console::default(), Player::new(Vec3::new(1000.0, 0.0, 0.0)));
        let mut tick = |p: &mut Player, x: f32| {
            p.pos.x = x;
            t.tick(&mut Scope { player: p, moving: &mut [], coins: 0, ticks: 0 }, &mut c);
            (p.pos.x, p.health)
        };
        assert_eq!(tick(&mut p, 1000.0).0, 1000.0);
        assert_eq!(tick(&mut p, 0.0).0, 5000.0);
        assert_eq!(tick(&mut p, 5000.0).0, 5000.0, "not straight back");
        assert_eq!(tick(&mut p, 6000.0).0, 6000.0);
        assert_eq!(tick(&mut p, 5000.0).0, 0.0);
        assert_eq!(tick(&mut p, 20000.0).1, 3);
        p.health = 9;
        tick(&mut p, 30000.0);
        assert_eq!(tick(&mut p, 20000.0).1, 9, "only once");
        assert_eq!(c.text(), ["hello"]);
    }

    #[test]
    fn mistakes_are_told() {
        let t = Trigger { run: vec!["play door".into(), "play Lift".into(), "jump".into()], ..Trigger::at([0.0; 3]) };
        let p = problems(&[t], &["lift"]);
        assert!(p.len() == 2 && p[0].contains("door") && p[1].contains("jump"), "{p:?}");
    }
}
