//! Real host diagnostics, separate from the teaching kernel and its P12 stream.
#[cfg(target_os = "linux")]
#[path = "pc_linux.rs"]
mod host;
#[cfg(windows)]
#[path = "pc_windows.rs"]
mod host;
#[cfg(not(any(target_os = "linux", windows)))]
compile_error!(
    "PulseTrace desktop currently supports Windows and Linux. Use --bin pulse for the lab."
);

mod pc_report;
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
const GIB: u64 = 1 << 30;
const HELP: &str = "PulseTrace • private desktop diagnostics
  pulsetrace [--seconds 5..300] [--private] [--no-history] [--no-open]
             [--output NEW.html] [--demo]
Default: observe for 15 seconds, then open a local HTML report.
--private     Skip process enumeration and names
--no-history  Skip the last seven days of accessible system events
--no-open     Save without opening a browser
--demo        Use a labeled fictional example, without sampling this computer";

#[derive(Default, Clone, Copy)]
struct Ticks {
    total: u64,
    busy: u64,
    wait: Option<u64>,
}
#[derive(Clone, Copy, Debug)]
struct Space {
    available: u64,
    total: u64,
}
impl Space {
    fn new(available: u64, total: u64) -> Option<Self> {
        (total > 0 && available <= total).then_some(Self { available, total })
    }
    fn percent(self) -> f64 {
        100.0 * (self.total - self.available) as f64 / self.total as f64
    }
}
#[derive(Clone)]
struct Process {
    pid: u32,
    born: u64,
    name: String,
    time: u64,
    rss: Option<u64>,
}
#[derive(Default)]
struct Snapshot {
    ticks: Option<Ticks>,
    ram: Option<Space>,
    apps: Vec<Process>,
}
#[derive(Default)]
struct Frame {
    cpu: Option<f64>,
    ram: Option<Space>,
    wait: Option<f64>,
}
#[derive(Default)]
struct App {
    ticks: u64,
    peak: Option<u64>,
}
#[derive(Default)]
struct Stats {
    frames: Vec<Frame>,
    apps: HashMap<String, App>,
    observed: u64,
    gaps: usize,
}
fn pct(n: u64, d: u64) -> Option<f64> {
    (d != 0 && n <= d).then(|| 100.0 * n as f64 / d as f64)
}
fn active(a: Ticks, b: Ticks) -> Option<(u64, f64, Option<f64>)> {
    let total = b.total.checked_sub(a.total)?;
    let busy = pct(b.busy.checked_sub(a.busy)?, total)?;
    let wait = a
        .wait
        .zip(b.wait)
        .and_then(|(x, y)| pct(y.checked_sub(x)?, total));
    Some((total, busy, wait))
}
impl Stats {
    fn record(&mut self, prev: &Snapshot, now: &Snapshot, elapsed: Duration) {
        let mut frame = Frame {
            ram: now.ram,
            ..Default::default()
        };
        let delta = prev.ticks.zip(now.ticks).and_then(|(a, b)| active(a, b));
        if elapsed > Duration::from_millis(2500) {
            self.gaps += 1
        }
        if let Some((d, b, w)) = delta {
            frame.cpu = Some(b);
            frame.wait = w;
            self.observed = self.observed.saturating_add(d);
        }
        // Pair by process lifetime, so a recycled PID cannot inherit another task's CPU.
        let old: HashMap<_, _> = prev.apps.iter().map(|p| ((p.pid, p.born), p)).collect();
        let mut totals = HashMap::<&str, u64>::new();
        for p in &now.apps {
            if let Some(n) = p.rss {
                let v = totals.entry(&p.name).or_default();
                *v = v.saturating_add(n);
            }
            if let (Some((total, _, _)), Some(start)) = (delta, old.get(&(p.pid, p.born))) {
                if start.name == p.name {
                    if let Some(n) = p.time.checked_sub(start.time).filter(|&n| n <= total) {
                        let app = self.apps.entry(p.name.clone()).or_default();
                        app.ticks = app.ticks.saturating_add(n);
                    }
                }
            }
        }
        for (name, n) in totals {
            let app = self.apps.entry(name.to_string()).or_default();
            app.peak = app.peak.max(Some(n));
        }
        self.frames.push(frame)
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(dead_code)] // Windows and Linux expose different incident categories.
enum Kind {
    Hang,
    Crash,
    Reboot,
    Bugcheck,
    Memory,
    Storage,
    Lockup,
}
struct Event {
    stamp: u64,
    kind: Kind,
}
#[derive(Default)]
struct History {
    events: Vec<Event>,
    checked: bool,
    partial: bool,
}
impl History {
    fn retain_recent(&mut self, now: u64) {
        self.events
            .retain(|e| e.stamp <= now && now - e.stamp <= 604800);
        self.events.sort_by_key(|e| std::cmp::Reverse(e.stamp));
        self.events.truncate(8);
    }
}
struct Report {
    stats: Stats,
    disk: Option<Space>,
    history: History,
    time: u64,
    elapsed: u64,
    no_names: bool,
    no_history: bool,
    demo: bool,
}
fn epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

// Fixed local utilities only. Drain a bounded amount of data while enforcing a timeout.
fn query(command: &mut Command, timeout: u64) -> Option<String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let stdout = child.stdout.take()?;
    let reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.take(512 * 1024 + 1).read_to_end(&mut bytes).ok()?;
        (bytes.len() <= 512 * 1024).then(|| String::from_utf8_lossy(&bytes).into_owned())
    });
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return reader.join().ok().flatten(),
            Ok(Some(_)) => return None,
            Ok(None) if started.elapsed() < Duration::from_secs(timeout) => {
                thread::sleep(Duration::from_millis(35))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}
struct Options {
    seconds: usize,
    no_names: bool,
    no_history: bool,
    demo: bool,
    open: bool,
    path: Option<PathBuf>,
}
fn options(args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut opts = Options {
        seconds: 15,
        no_names: false,
        no_history: false,
        demo: false,
        open: true,
        path: None,
    };
    let mut it = args;
    while let Some(s) = it.next() {
        match s.as_str() {
            "--private" => opts.no_names = true,
            "--no-history" => opts.no_history = true,
            "--demo" => opts.demo = true,
            "--no-open" => opts.open = false,
            "--seconds" => {
                opts.seconds = it
                    .next()
                    .and_then(|s| s.parse().ok())
                    .filter(|n| (5..=300).contains(n))
                    .ok_or("Choose 5 to 300 seconds")?
            }
            "--output" => {
                let p = PathBuf::from(it.next().ok_or("Expected a new .html file")?);
                if p.extension().and_then(|x| x.to_str()) != Some("html") {
                    return Err("Output must end in .html".into());
                }
                opts.path = Some(p)
            }
            _ => return Err(format!("Unknown option {s}\n{HELP}")),
        }
    }
    Ok(opts)
}
fn collect(o: &Options) -> Report {
    let mut stats = Stats::default();
    let mut prev = host::snapshot(!o.no_names);
    let start = Instant::now();
    let mut last = start;
    for i in 1..=o.seconds {
        print!("\r  Observing activity    {i:>3} / {} s   ", o.seconds);
        let _ = io::stdout().flush();
        thread::sleep(Duration::from_secs(1).saturating_sub(last.elapsed()));
        let now = host::snapshot(!o.no_names);
        let end = Instant::now();
        stats.record(&prev, &now, end - last);
        last = end;
        prev = now;
    }
    println!("\n  Checking free space and preparing your report...");
    let disk = host::disk();
    let mut history = if o.no_history {
        History::default()
    } else {
        host::history()
    };
    let time = epoch();
    history.retain_recent(time);
    Report {
        stats,
        disk,
        history,
        time,
        elapsed: (last - start).as_secs(),
        no_names: o.no_names,
        no_history: o.no_history,
        demo: false,
    }
}
fn example(o: &Options) -> Report {
    let mut stats = Stats::default();
    for (i, cpu) in [
        21., 32., 54., 43., 25., 48., 56., 63., 29., 38., 44., 56., 61., 49., 32.,
    ]
    .into_iter()
    .enumerate()
    {
        stats.frames.push(Frame {
            cpu: Some(cpu),
            ram: Space::new((1200 - i as u64 * 58) * 1024 * 1024, 8 * GIB),
            wait: None,
        });
    }
    stats.observed = 1000;
    if !o.no_names {
        for (name, ticks, mb) in [
            ("Browser", 183, 3530),
            ("Video editor", 145, 2130),
            ("Music player", 29, 318),
        ] {
            stats.apps.insert(
                name.into(),
                App {
                    ticks,
                    peak: Some(mb * 1024 * 1024),
                },
            );
        }
    }
    let time = 1798711200;
    let history = if o.no_history {
        History::default()
    } else {
        History {
            events: vec![
                Event {
                    stamp: time - 3800,
                    kind: Kind::Hang,
                },
                Event {
                    stamp: time - 88000,
                    kind: Kind::Crash,
                },
            ],
            checked: true,
            partial: false,
        }
    };
    Report {
        stats,
        disk: Space::new(74 * GIB, 256 * GIB),
        history,
        time,
        elapsed: 15,
        no_names: o.no_names,
        no_history: o.no_history,
        demo: true,
    }
}
fn save(path: &Path, html: &str) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut f = options.open(path)?;
    f.write_all(html.as_bytes())?;
    f.sync_all()
}
fn run() -> Result<(), String> {
    if std::env::args().any(|s| s == "--help" || s == "-h") {
        println!("{HELP}");
        return Ok(());
    }
    let opts = options(std::env::args().skip(1))?;
    let path = if let Some(ref p) = opts.path {
        std::env::current_dir().map_err(|e| e.to_string())?.join(p)
    } else {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let dir = home.join("PulseTrace");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        dir.join(format!(
            "PulseTrace-{}-{}.html",
            epoch(),
            std::process::id()
        ))
    };
    if path.try_exists().map_err(|e| e.to_string())? {
        return Err(format!(
            "A file already exists at {}. Choose a new name.",
            path.display()
        ));
    }
    println!("\n  PulseTrace   /   Computer check\n  Keep using the computer as usual. Your apps and settings will stay as they are.");
    println!(
        "  Local report   {}   /   {}",
        if opts.no_names {
            "app names off"
        } else {
            "app names included"
        },
        if opts.no_history {
            "event history off"
        } else {
            "recent events enabled"
        }
    );
    let r = if opts.demo {
        example(&opts)
    } else {
        collect(&opts)
    };
    let html = pc_report::render(&r);
    save(&path, &html).map_err(|e| format!("Could not save {}. {e}", path.display()))?;
    println!(
        "  {}\n  Saved {}\n",
        pc_report::headline(&r),
        path.display()
    );
    if opts.open && !host::open(&path) {
        eprintln!("Open the saved file in your browser.")
    }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("PulseTrace: {e}");
        std::process::exit(1)
    }
}
#[cfg(test)]
#[path = "pc_tests.rs"]
mod tests;
