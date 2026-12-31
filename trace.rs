//! Strict trace decoder and evidence extraction. No dependency on scenario names.
use crate::machine::*;
use std::fmt::Write;
pub const MAX_BYTES: usize = 65536;
pub fn parse(line: &str) -> Result<Event, String> {
    let mut parts = line.split_ascii_whitespace();
    if parts.next() != Some("P12") {
        return Err("Expected a P12 serial record".into());
    }
    let mut field = || {
        parts
            .next()
            .and_then(|s| s.parse::<u16>().ok())
            .ok_or_else(|| "Invalid numeric field".to_string())
    };
    let seq = field()?;
    let tick = field()?;
    let mut byte = || u8::try_from(field()?).map_err(|_| "Value exceeds 255".to_string());
    let e = Event {
        seq,
        tick,
        task: byte()?,
        kind: byte()?,
        arg: byte()?,
        used: byte()?,
    };
    if parts.next().is_some() {
        return Err("Extra fields".into());
    }
    Ok(e)
}
fn terminal(kind: u8) -> bool {
    matches!(kind, STOP | PANIC | OOM | FAULT)
}

#[derive(Default)]
pub struct Trace {
    pub events: Vec<Event>,
    owners: [u8; TASKS],
    held: [u8; TASKS],
    waiting: [u8; TASKS],
    finished: [bool; TASKS],
    pub peak: u8,
    pub waits: usize,
    pub cycle: Vec<u8>,
}
impl Trace {
    pub fn append(&mut self, e: Event) -> Result<(), String> {
        let bad = || format!("Record {} violates the P12 protocol", self.events.len());
        if self.events.len() != e.seq as usize
            || e.seq > LIMIT + 1
            || e.tick > LIMIT
            || e.used > PAGES as u8
            || e.kind > FAULT
        {
            return Err(bad());
        }
        if self.events.is_empty() {
            if e.tick != 0
                || e.task != 0
                || e.kind != BOOT
                || e.used != 0
                || !(1..=4).contains(&e.arg)
            {
                return Err(bad());
            }
        } else {
            let prev = self.events.last().unwrap();
            let min_tick = prev.tick
                + if prev.kind == IDLE {
                    prev.arg as u16 - 1
                } else {
                    0
                };
            if terminal(prev.kind)
                || e.kind == BOOT
                || e.tick < min_tick
                || e.tick > min_tick + 1
                || (e.tick == min_tick && e.kind != STOP)
            {
                return Err(bad());
            }
            let mut expected = prev.used;
            if e.kind == STOP || e.kind == IDLE {
                if e.task != 0
                    || e.kind == IDLE && (e.arg == 0 || e.tick + e.arg as u16 > LIMIT + 1)
                    || e.kind == STOP && e.arg > 2
                {
                    return Err(bad());
                }
                let n = self.events[0].arg as usize;
                if e.kind == STOP
                    && match e.arg {
                        0 => !self.finished[..n].iter().all(|v| *v),
                        1 => !self.waiting[..n]
                            .iter()
                            .enumerate()
                            .all(|(i, w)| self.finished[i] || *w != 0),
                        _ => e.tick != LIMIT,
                    }
                {
                    return Err(bad());
                }
            } else {
                if e.task == 0 || e.task > self.events[0].arg {
                    return Err(bad());
                }
                let i = e.task as usize - 1;
                if self.finished[i] {
                    return Err(bad());
                }
                if self.waiting[i] != 0 && (e.kind != LOCK || e.arg != self.waiting[i]) {
                    return Err(bad());
                }
                match e.kind {
                    ALLOC if e.arg > 0 => expected = expected.checked_add(e.arg).ok_or_else(bad)?,
                    FREE if e.arg > 0 && e.arg <= self.owners[i] => expected -= e.arg,
                    END if e.arg == 0 => expected -= self.owners[i],
                    LOCK | UNLOCK if (1..=4).contains(&e.arg) => {
                        let owner = self.held[e.arg as usize - 1];
                        if owner != if e.kind == LOCK { 0 } else { e.task } {
                            return Err(bad());
                        }
                    }
                    WAIT if (1..=4).contains(&(e.arg / 10))
                        && e.arg % 10 != 0
                        && self.held[(e.arg / 10 - 1) as usize] == e.arg % 10 => {}
                    RUN if e.arg == 1 => {}
                    PANIC | SLEEP if e.arg > 0 => {}
                    OOM if e.arg as usize > PAGES - prev.used as usize => {}
                    FAULT => {}
                    _ => return Err(bad()),
                }
            }
            if expected != e.used {
                return Err(bad());
            }
        }
        if e.task > 0 {
            let i = e.task as usize - 1;
            match e.kind {
                ALLOC => self.owners[i] += e.arg,
                FREE => self.owners[i] -= e.arg,
                WAIT => {
                    self.waits += 1;
                    self.waiting[i] = e.arg / 10
                }
                LOCK => {
                    self.held[e.arg as usize - 1] = e.task;
                    self.waiting[i] = 0
                }
                UNLOCK => self.held[e.arg as usize - 1] = 0,
                END => {
                    self.owners[i] = 0;
                    self.finished[i] = true;
                    for lock in &mut self.held {
                        if *lock == e.task {
                            *lock = 0
                        }
                    }
                }
                _ => {}
            }
        }
        self.peak = self.peak.max(e.used);
        self.events.push(e);
        if e.kind == STOP && e.arg == 1 {
            self.cycle = self.find_cycle();
            if self.cycle.is_empty() {
                self.events.pop();
                return Err(bad_record(e.seq));
            }
        }
        Ok(())
    }
    fn find_cycle(&self) -> Vec<u8> {
        for first in 1..=4 {
            let mut path = vec![];
            let mut id = first;
            while id != 0 {
                if let Some(pos) = path.iter().position(|&n| n == id) {
                    path.push(id);
                    return path[pos..].to_vec();
                }
                path.push(id);
                let lock = self.waiting[id as usize - 1];
                if lock == 0 {
                    break;
                }
                id = self.held[lock as usize - 1];
            }
        }
        Vec::new()
    }
    pub fn read(data: &[u8]) -> Result<Self, String> {
        if data.len() > MAX_BYTES {
            return Err("Trace exceeds 64 KiB".into());
        }
        let mut t = Self::default();
        for line in std::str::from_utf8(data)
            .map_err(|_| "Expected UTF-8")?
            .lines()
        {
            t.append(parse(line)?)?
        }
        if t.events.is_empty() {
            return Err("Empty trace".into());
        }
        Ok(t)
    }
    pub fn state(&self) -> &'static str {
        match self.events.last().map(|e| (e.kind, e.arg)) {
            Some((STOP, 0)) => "complete",
            Some((STOP, 1)) => "deadlock",
            Some((STOP, 2)) => "timeout",
            Some((PANIC, _)) => "panic",
            Some((OOM, _)) => "exhausted",
            Some((FAULT, _)) => "fault",
            _ => "incomplete",
        }
    }
    pub fn json(&self, names: &[String]) -> String {
        // Names are compiler-validated ASCII identifiers. All other data is numeric or static.
        let mut s = format!(
            r#"{{"state":"{}","peak":{},"waits":{},"cycle":{:?},"names":{:?},"events":["#,
            self.state(),
            self.peak,
            self.waits,
            self.cycle,
            names
        );
        for e in &self.events {
            if e.seq > 0 {
                s.push(',')
            }
            let _ = write!(
                s,
                "[{},{},{},{},{},{}]",
                e.seq, e.tick, e.task, e.kind, e.arg, e.used
            );
        }
        s.push_str("]}");
        s
    }
}
fn bad_record(n: u16) -> String {
    format!("No lock cycle supports stop record {n}")
}
