//! VaultDB v1. One sequential writer per run. Each frame is independently recoverable.
use crate::{machine::*, trace::*};
pub const MAGIC: &[u8; 8] = b"VAULT12\x01";
pub fn crc(bytes: &[u8]) -> u32 {
    let mut c = u32::MAX;
    for b in bytes {
        c ^= *b as u32;
        for _ in 0..8 {
            c = (c >> 1) ^ if c & 1 != 0 { 0xedb88320 } else { 0 }
        }
    }
    !c
}
pub fn encode(e: Event) -> [u8; 12] {
    let mut data = [0; 12];
    data[..2].copy_from_slice(&e.seq.to_le_bytes());
    data[2..4].copy_from_slice(&e.tick.to_le_bytes());
    data[4..8].copy_from_slice(&[e.task, e.kind, e.arg, e.used]);
    let sum = crc(&data[..8]);
    data[8..].copy_from_slice(&sum.to_le_bytes());
    data
}

pub fn open(data: &[u8], allow_partial: bool) -> Result<Trace, String> {
    if data.len() > MAX_BYTES || !data.starts_with(MAGIC) {
        return Err("Invalid VaultDB header or size".into());
    }
    let records = &data[MAGIC.len()..];
    if records.len() % 12 != 0 && !allow_partial {
        return Err(
            "Torn final record. Use salvage to write the validated prefix to a new file".into(),
        );
    }
    let mut t = Trace::default();
    for (i, r) in records.chunks_exact(12).enumerate() {
        if crc(&r[..8]).to_le_bytes() != r[8..] {
            return Err(format!("Frame {i} failed CRC32"));
        }
        t.append(Event {
            seq: u16::from_le_bytes([r[0], r[1]]),
            tick: u16::from_le_bytes([r[2], r[3]]),
            task: r[4],
            kind: r[5],
            arg: r[6],
            used: r[7],
        })?
    }
    if t.events.is_empty() {
        return Err("Missing boot frame".into());
    }
    Ok(t)
}
pub fn decode(data: &[u8]) -> Result<Trace, String> {
    if data.starts_with(MAGIC) {
        open(data, false)
    } else {
        Trace::read(data)
    }
}
#[cfg(not(target_arch = "wasm32"))]
pub struct Index<'a> {
    rows: &'a [Event],
    by_task: [Vec<usize>; TASKS + 1],
}
#[cfg(not(target_arch = "wasm32"))]
impl<'a> Index<'a> {
    pub fn new(t: &'a Trace) -> Self {
        let mut by_task = std::array::from_fn(|_| Vec::new());
        for e in &t.events {
            by_task[e.task as usize].push(e.seq as usize)
        }
        Self {
            rows: &t.events,
            by_task,
        }
    }
    pub fn range(&self, tick: u16, task: Option<usize>) -> Vec<&Event> {
        let start = self.rows.partition_point(|e| e.tick < tick);
        if let Some(id) = task {
            let offsets = &self.by_task[id];
            offsets[offsets.partition_point(|&n| n < start)..]
                .iter()
                .map(|&n| &self.rows[n])
                .collect()
        } else {
            self.rows[start..].iter().collect()
        }
    }
}
