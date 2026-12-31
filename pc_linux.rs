use super::*;
pub const OS: &str = "Linux";
pub const VOLUME: &str = "Root filesystem /";
fn cpu(raw: &str) -> Option<Ticks> {
    let mut fields = raw.lines().next()?.split_whitespace();
    if fields.next()? != "cpu" {
        return None;
    }
    // guest and guest_nice are already included in the first two counters.
    let v = fields
        .take(8)
        .map(|s| s.parse::<u64>())
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if v.len() < 4 {
        return None;
    }
    let total = v.iter().try_fold(0u64, |a, n| a.checked_add(*n))?;
    let busy = total - v[3] - v.get(4).unwrap_or(&0) - v.get(7).unwrap_or(&0);
    Some(Ticks {
        total,
        busy,
        wait: v.get(4).copied(),
    })
}
fn ram(raw: &str) -> Option<Space> {
    let kb = |key: &str| {
        raw.lines()
            .find_map(|l| l.strip_prefix(key))?
            .split_whitespace()
            .next()?
            .parse::<u64>()
            .ok()?
            .checked_mul(1024)
    };
    Space::new(kb("MemAvailable:")?, kb("MemTotal:")?)
}
fn process(pid: u32, raw: &str, page: u64) -> Option<Process> {
    // comm can contain spaces, parentheses and newlines.
    let a = raw.find('(')? + 1;
    let b = raw.rfind(')')?;
    let name = raw
        .get(a..b)?
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>();
    if name.is_empty() {
        return None;
    }
    let v: Vec<_> = raw[b + 1..].split_ascii_whitespace().take(22).collect();
    let field = |i: usize| v.get(i)?.parse::<u64>().ok();
    let rss = field(21).and_then(|n| n.checked_mul(page));
    Some(Process {
        pid,
        born: field(19)?,
        name,
        time: field(11)?.checked_add(field(12)?)?,
        rss,
    })
}
pub fn snapshot(names: bool) -> Snapshot {
    let ticks = fs::read_to_string("/proc/stat").ok().and_then(|s| cpu(&s));
    let ram = fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|s| ram(&s));
    let mut apps = Vec::new();
    if names {
        extern "C" {
            fn getpagesize() -> i32;
        }
        // SAFETY: Linux libc returns the process page size with no input or side effects.
        let page = unsafe { getpagesize() } as u64;
        if let Ok(list) = fs::read_dir("/proc") {
            for entry in list.flatten() {
                let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
                    continue;
                };
                if let Ok(row) = fs::read_to_string(entry.path().join("stat")) {
                    if let Some(p) = process(pid, &row, page) {
                        apps.push(p)
                    }
                }
            }
        }
    }
    Snapshot { ticks, ram, apps }
}
pub fn disk() -> Option<Space> {
    let raw = query(
        Command::new("/usr/bin/df")
            .env("LC_ALL", "C")
            .args(["-k", "--output=size,avail", "/"]),
        3,
    )?;
    let mut fields = raw.lines().last()?.split_whitespace();
    let mut next = || fields.next()?.parse::<u64>().ok()?.checked_mul(1024);
    let total = next()?;
    Space::new(next()?, total)
}
fn parse_history(raw: &str) -> History {
    let mut h = History {
        checked: true,
        ..Default::default()
    };
    for line in raw.lines() {
        let Some(stamp) = line
            .split_whitespace()
            .next()
            .and_then(|f| f.split('.').next())
            .and_then(|s| s.parse().ok())
        else {
            continue;
        };
        let l = line.to_ascii_lowercase();
        let kind = if l.contains("out of memory: killed process")
            || l.contains("oom-kill:")
            || l.contains("memory cgroup out of memory")
        {
            Kind::Memory
        } else if l.contains("dumped core") && l.contains("systemd-coredump") {
            Kind::Crash
        } else if l.contains("soft lockup")
            || l.contains("hard lockup")
            || l.contains("blocked for more than")
        {
            Kind::Lockup
        } else if l.contains("i/o error") {
            Kind::Storage
        } else {
            continue;
        };
        h.events.push(Event { stamp, kind });
    }
    h
}
pub fn history() -> History {
    let mut cmd = Command::new("/usr/bin/journalctl");
    cmd.env("LC_ALL","C").args(["--since=7 days ago","--no-pager","--quiet","--output=short-unix",
        "--lines=60","--case-sensitive=no",
        "--grep=out of memory: killed process|oom-kill:|memory cgroup out of memory|dumped core|soft lockup|hard lockup|blocked for more than|I/O error",
        "_TRANSPORT=kernel","+","SYSLOG_IDENTIFIER=systemd-coredump"]);
    query(&mut cmd, 6)
        .map(|s| parse_history(&s))
        .unwrap_or_default()
}
pub fn open(path: &Path) -> bool {
    Command::new("/usr/bin/xdg-open").arg(path).spawn().is_ok()
}
#[test]
fn linux_counters() {
    let t = cpu("cpu 30 10 12 50 20 1 2 3 12 7").unwrap();
    assert_eq!((t.total, t.busy, t.wait), (128, 55, Some(20)));
    assert!(cpu("cpu 3 2").is_none());
    assert_eq!(
        ram("MemAvailable: 2 kB\nMemTotal: 10 kB")
            .unwrap()
            .available,
        2048
    );
    let p = process(
        33,
        "33 (test ) app) S 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21",
        4096,
    )
    .unwrap();
    assert_eq!((p.time, p.born, p.rss), (23, 19, Some(21 * 4096)));
    assert_eq!(p.name, "test ) app");
    let h=parse_history("100.44 device kernel: Out of memory: Killed process 1\n101.7 systemd-coredump: dumped core\n102.3 host kernel: soft lockup\n103.0 host kernel: I/O error");
    assert_eq!(
        h.events.iter().map(|e| e.kind).collect::<Vec<_>>(),
        vec![Kind::Memory, Kind::Crash, Kind::Lockup, Kind::Storage]
    );
}
