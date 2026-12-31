//! Shared, bounded scheduler. This file runs unchanged in the kernel, CLI and Wasm.
pub const TASKS: usize = 4;
pub const SLOTS: usize = 48;
pub const PAGES: usize = 16;
pub const SIZE: usize = 4 + TASKS * SLOTS * 2;
pub const LIMIT: u16 = 512;
pub type Program = [u8; SIZE];

pub const BOOT: u8 = 0;
pub const RUN: u8 = 1;
pub const ALLOC: u8 = 2;
pub const FREE: u8 = 3;
pub const SLEEP: u8 = 4;
pub const LOCK: u8 = 5;
pub const UNLOCK: u8 = 6;
pub const WAIT: u8 = 7;
pub const END: u8 = 8;
pub const OOM: u8 = 9;
pub const PANIC: u8 = 10;
pub const STOP: u8 = 11;
pub const IDLE: u8 = 12;
pub const FAULT: u8 = 13;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub seq: u16,
    pub tick: u16,
    pub task: u8,
    pub kind: u8,
    pub arg: u8,
    pub used: u8,
}

impl core::fmt::Display for Event {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        write!(
            f,
            "P12 {} {} {} {} {} {}",
            self.seq, self.tick, self.task, self.kind, self.arg, self.used
        )
    }
}

pub trait Memory {
    // Exercise a real page on allocation/release. Fail if the ownership marker changed.
    fn page(&mut self, index: usize, before: u8, after: u8) -> bool;
}

struct Pool<M> {
    owners: [u8; PAGES],
    memory: M,
    used: u8,
}
impl<M: Memory> Pool<M> {
    fn change(&mut self, from: u8, to: u8, mut count: u8) -> Result<(), u8> {
        if self.owners.iter().filter(|&&v| v == from).count() < count as usize {
            return Err(if from == 0 { OOM } else { FAULT });
        }
        for (index, owner) in self.owners.iter_mut().enumerate() {
            if count == 0 {
                break;
            }
            if *owner == from {
                if !self.memory.page(index, from, to) {
                    return Err(FAULT);
                }
                *owner = to;
                if to == 0 {
                    self.used -= 1
                } else {
                    self.used += 1
                }
                count -= 1;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Default)]
struct Task {
    pc: usize,
    wake: u16,
    done: bool,
    blocked: u8,
}

pub fn execute(program: &Program, memory: impl Memory, mut emit: impl FnMut(Event)) -> u8 {
    let mut pool = Pool {
        owners: [0; PAGES],
        memory,
        used: 0,
    };
    let mut tasks = [Task::default(); TASKS];
    let mut locks = [0u8; 4];
    let mut seq = 0;
    let mut tick = 0u16;
    let mut next = 0;
    macro_rules! log {
        ($id:expr,$kind:expr,$arg:expr) => {{
            emit(Event {
                seq,
                tick,
                task: $id,
                kind: $kind,
                arg: $arg,
                used: pool.used,
            });
            seq += 1;
            let _ = seq;
        }};
    }
    for (i, t) in tasks.iter_mut().enumerate() {
        t.done = program[4 + i * SLOTS * 2] == 0;
    }
    let count = tasks.iter().filter(|t| !t.done).count() as u8;
    log!(0, BOOT, count);
    if &program[..4] != b"M12!" || count == 0 {
        log!(0, FAULT, 0);
        return FAULT;
    }
    loop {
        if tasks.iter().all(|t| t.done) {
            log!(0, STOP, 0);
            return STOP;
        }
        if tick >= LIMIT {
            log!(0, STOP, 2);
            return STOP;
        }
        tick += 1;
        let mut selected = None;
        let mut wake = u16::MAX;
        for _ in 0..TASKS {
            let i = next;
            next = (next + 1) % TASKS;
            let t = &tasks[i];
            if t.done {
                continue;
            }
            if t.wake > tick {
                wake = wake.min(t.wake);
                continue;
            }
            if t.blocked != 0 && locks[t.blocked as usize - 1] != 0 {
                continue;
            }
            selected = Some(i);
            break;
        }
        let Some(i) = selected else {
            if wake != u16::MAX {
                let wait = (wake - tick).min(LIMIT - tick + 1);
                log!(0, IDLE, wait as u8);
                tick += wait - 1;
                continue;
            }
            log!(0, STOP, 1);
            return STOP;
        };
        let id = (i + 1) as u8;
        let task = &mut tasks[i];
        if task.pc >= SLOTS {
            log!(id, FAULT, 0);
            return FAULT;
        }
        let a = 4 + (i * SLOTS + task.pc) * 2;
        let op = program[a];
        let n = program[a + 1];
        task.blocked = 0;
        task.pc += 1;
        let outcome = match op {
            RUN if n > 0 => Ok(()),
            ALLOC if n > 0 => pool.change(0, id, n),
            FREE if n > 0 => pool.change(id, 0, n),
            SLEEP if n > 0 => {
                task.wake = tick + 1 + n as u16;
                Ok(())
            }
            LOCK | UNLOCK if (1..=4).contains(&n) => {
                let lock = &mut locks[n as usize - 1];
                if op == UNLOCK {
                    if *lock == id {
                        *lock = 0;
                        Ok(())
                    } else {
                        Err(FAULT)
                    }
                } else if *lock == 0 {
                    *lock = id;
                    Ok(())
                } else {
                    task.pc -= 1;
                    task.blocked = n;
                    log!(id, WAIT, n * 10 + *lock);
                    continue;
                }
            }
            END => {
                task.done = true;
                let amount = pool.owners.iter().filter(|&&o| o == id).count() as u8;
                for owner in &mut locks {
                    if *owner == id {
                        *owner = 0
                    }
                }
                pool.change(id, 0, amount)
            }
            PANIC => Err(PANIC),
            _ => Err(FAULT),
        };
        if let Err(kind) = outcome {
            log!(id, kind, n);
            return kind;
        }
        log!(id, op, n);
    }
}
