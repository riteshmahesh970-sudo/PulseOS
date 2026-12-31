mod machine;
mod minilang;
#[cfg(test)]
mod tests;
mod trace;
mod vault;
use std::{
    env,
    error::Error,
    fs::{File, OpenOptions},
    io::{self, BufRead, Read, Write},
    time::Instant,
};
use trace::*;

type AppResult<T = ()> = Result<T, Box<dyn Error>>;
fn create(path: &str) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}
fn read(path: &str) -> AppResult<Vec<u8>> {
    let mut data = Vec::new();
    File::open(path)?
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut data)?;
    if data.len() > MAX_BYTES {
        return Err("Input exceeds 64 KiB".into());
    }
    Ok(data)
}
fn record(path: &str, raw: Option<&String>) -> AppResult {
    let mut t = Trace::default();
    let mut serial = raw.map(|name| create(name)).transpose()?;
    let mut input = io::stdin().lock().take(MAX_BYTES as u64 + 1);
    let mut file = None;
    let mut line = String::new();
    loop {
        line.clear();
        if input.read_line(&mut line)? == 0 {
            break;
        }
        if let Some(copy) = serial.as_mut() {
            copy.write_all(line.as_bytes())?;
        }
        if input.limit() == 0 || !line.ends_with('\n') {
            return Err("Input too long or torn serial line".into());
        }
        let e = parse(&line)?;
        t.append(e)?;
        if file.is_none() {
            let mut f = create(path)?;
            f.write_all(vault::MAGIC)?;
            file = Some(f)
        }
        let f = file.as_mut().unwrap();
        f.write_all(&vault::encode(e))?;
        f.sync_data()?;
        if env::var_os("PULSE_LIVE").is_some() {
            eprintln!("{e}")
        }
    }
    if t.state() == "incomplete" {
        return Err("Incomplete stream. Valid prefix retained".into());
    }
    println!("{}", t.json(&[]));
    Ok(())
}
const USAGE: &str = concat!(
    "pulse sim FILE | compile FILE BIN | record NEW.vdb [NEW.log] < FILE.log | ",
    "report FILE | query FILE [FROM_TICK [TASK]] | salvage FILE NEW.vdb | bench FILE.vdb"
);
fn command(args: &[String]) -> AppResult {
    let arg = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
    match (arg(1), args.len()) {
        ("compile", 4) | ("sim", 3) => {
            let script = minilang::compile(std::str::from_utf8(&read(arg(2))?)?)?;
            if arg(1) == "compile" {
                create(arg(3))?.write_all(&script.bytes)?;
                eprintln!("Compiled {} tasks", script.names.len());
            } else {
                for e in minilang::simulate(&script.bytes) {
                    println!("{e}")
                }
            }
        }
        ("record", 3..=4) => record(arg(2), args.get(3))?,
        ("report", 3) => println!("{}", vault::decode(&read(arg(2))?)?.json(&[])),
        ("salvage", 4) => {
            let data = read(arg(2))?;
            let t = vault::open(&data, true)?;
            let len = vault::MAGIC.len() + 12 * t.events.len();
            let mut f = create(arg(3))?;
            f.write_all(&data[..len])?;
            f.sync_all()?;
            println!(
                "{} frames, {} torn bytes omitted, {}",
                t.events.len(),
                data.len() - len,
                t.state()
            );
        }
        ("query", 3..=5) => {
            let t = vault::decode(&read(arg(2))?)?;
            let tick = args
                .get(3)
                .map(|s| s.parse::<u16>())
                .transpose()?
                .unwrap_or(0);
            let task = args.get(4).map(|s| s.parse::<usize>()).transpose()?;
            if task.is_some_and(|n| n > machine::TASKS) {
                return Err("Task must be 0..4".into());
            }
            for e in vault::Index::new(&t).range(tick, task) {
                println!("{e}")
            }
        }
        ("bench", 3) => {
            let data = read(arg(2))?;
            let n = 10000;
            let start = Instant::now();
            let mut total = 0;
            for _ in 0..n {
                total += std::hint::black_box(vault::open(std::hint::black_box(&data), false)?)
                    .events
                    .len()
            }
            println!(
                "{n} decodes, {total} records, {} ns elapsed (in-memory CRC + trace validation)",
                start.elapsed().as_nanos()
            )
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
fn main() {
    if let Err(e) = command(&env::args().collect::<Vec<_>>()) {
        eprintln!("pulse: {e}");
        std::process::exit(1)
    }
}
