use super::*;
use std::fmt::Write;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Finding {
    Ram,
    Cpu,
    Disk,
    Io,
    Gap,
    Limited,
    History,
    Quiet,
}
fn sustained(s: &Stats, metric: impl Fn(&Frame) -> Option<f64>, threshold: f64) -> bool {
    let n = s.frames.len();
    n >= 5
        && s.frames
            .iter()
            .filter(|f| metric(f).is_some_and(|v| v >= threshold))
            .count()
            * 5
            >= n * 3
}
fn findings(r: &Report) -> Vec<Finding> {
    let mut result = vec![];
    let s = &r.stats;
    if sustained(s, |f| f.ram.map(Space::percent), 90.) {
        result.push(Finding::Ram)
    }
    if sustained(s, |f| f.cpu, 85.) {
        result.push(Finding::Cpu)
    }
    if r.disk
        .is_some_and(|d| d.available < 2 * GIB || (d.available < 20 * GIB && d.percent() > 90.))
    {
        result.push(Finding::Disk)
    }
    if sustained(s, |f| f.wait, 15.) {
        result.push(Finding::Io)
    }
    if s.gaps > 0 {
        result.push(Finding::Gap)
    }
    if r.disk.is_none()
        || s.frames.is_empty()
        || s.frames.iter().any(|f| f.cpu.is_none() || f.ram.is_none())
    {
        result.push(Finding::Limited)
    }
    if result.is_empty() {
        result.push(if r.history.events.is_empty() {
            Finding::Quiet
        } else {
            Finding::History
        })
    }
    result
}
impl Finding {
    fn advice(self) -> (&'static str, &'static str, &'static str) {
        match self{
            Self::Ram=>("Memory stayed nearly full","For much of this check, only 10% of RAM or less was available. Switching between apps can feel slow when memory is tight.","Save your work. Close an unused app or a group of tabs, then repeat the check before considering a RAM upgrade."),
            Self::Cpu=>("The processor stayed busy","Total CPU use reached at least 85% for much of this check. Other work may have had to wait.","If a video export, update or build is running, let it finish and compare a second check. For other apps, save your work before closing anything."),
            Self::Disk=>("The system drive is low on space","Very little space is available for temporary files or updates.","Review storage settings. Move large personal files you recognize to a backup. Leave system files alone."),
            Self::Io=>("The system reported long I/O waits","Linux reported at least 15% I/O wait for much of this check. I/O wait is approximate and cannot identify a failing drive.","Let large copies or backups finish. Check the event list for storage errors and repeat the check."),
            Self::Gap=>("Sampling was interrupted","One or more samples took longer than 2.5 seconds. Sleep, scheduling delays or a freeze can cause gaps.","Run again while the computer is awake. Compare the time of any pause with the system event list."),
            Self::History=>("Recent events are worth checking","The measured resources did not stay above the warning levels. The system recorded events that could help explain an earlier interruption.","Compare the event times below with when you noticed the problem. Two entries may describe the same incident."),
            Self::Limited=>("Some measurements are missing","The operating system did not return every counter. Missing measurements are marked unavailable.","Repeat on the affected computer in a regular desktop session. Read the available measurements separately."),
            Self::Quiet=>("No sustained pressure detected","There was no sustained CPU or memory warning or low-space alert in this short sample. Brief or earlier issues can be missed.","If the problem comes back, run another check while it is happening. Try a longer observation with the --seconds 60 option.")
        }
    }
    fn tone(self) -> &'static str {
        match self {
            Self::Quiet => "calm",
            Self::Limited | Self::History | Self::Gap => "info",
            _ => "alert",
        }
    }
}
pub fn headline(r: &Report) -> &'static str {
    findings(r)[0].advice().0
}
impl Kind {
    fn note(self) -> (&'static str, &'static str) {
        match self{
            Self::Hang=>("Application stopped responding","A program stopped responding. If the same activity repeats this, check that app for an update."),
            Self::Crash=>("Application crash recorded","A program exited unexpectedly. Compare the time with what you were doing and check for recurring failures."),
            Self::Reboot=>("Unexpected restart","Windows recorded an unclean shutdown. This event alone cannot distinguish a power loss, forced shutdown or crash."),
            Self::Bugcheck=>("Windows stop error","Windows recorded a system crash. Check Reliability Monitor for the stop code and recent driver changes."),
            Self::Memory=>("Memory exhaustion reported","The system or a memory-limited workload ran short of memory. Check what was running at the time."),
            Self::Storage=>("Storage I/O error","A read or write failed. Back up important files and review the drive diagnostics if this repeats."),
            Self::Lockup=>("Kernel delay reported","Linux reported a blocked task or a lockup. Check whether it repeats during the same workload.")
        }
    }
}
fn escape(s: &str) -> String {
    s.chars()
        .filter(|c| {
            !c.is_control() && !matches!(*c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        .take(72)
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
// Gregorian date for non-negative Unix seconds. Reports use UTC on both hosts.
fn utc(seconds: u64) -> String {
    let days = (seconds / 86400) as i64 + 719468;
    let era = days / 146097;
    let day = days - era * 146097;
    let y = (day - day / 1460 + day / 36524 - day / 146096) / 365;
    let d = day - (365 * y + y / 4 - y / 100);
    let m = (5 * d + 2) / 153;
    let dd = d - (153 * m + 2) / 5 + 1;
    let mm = if m < 10 { m + 3 } else { m - 9 };
    let yyyy = y + 400 * era + if mm <= 2 { 1 } else { 0 };
    format!(
        "{yyyy:04}-{mm:02}-{dd:02}  {:02}:{:02} UTC",
        seconds / 3600 % 24,
        seconds / 60 % 60
    )
}
fn size(n: u64) -> String {
    if n < GIB {
        format!("{:.0} MiB", n as f64 / (1 << 20) as f64)
    } else {
        format!("{:.1} GiB", n as f64 / GIB as f64)
    }
}
fn percent(n: f64) -> String {
    format!("{:.0}%", n)
}
fn chart(v: &[Option<f64>]) -> String {
    let mut line = String::new();
    let mut pen = false;
    for (i, value) in v.iter().enumerate() {
        if let Some(p) = value {
            let x = 300. * i as f64 / v.len().saturating_sub(1).max(1) as f64;
            let _ = write!(
                line,
                "{} {x:.1} {:.1} ",
                if pen { "L" } else { "M" },
                56. - p * 0.52
            );
            pen = true
        } else {
            pen = false
        }
    }
    format!(
        r#"<svg class="chart" viewBox="0 0 300 60" preserveAspectRatio="none" aria-hidden="true"><path d="M0 4H300 M0 30H300 M0 56H300" stroke="currentColor" opacity=".15" fill="none"/><path d="{line}" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linejoin="round" vector-effect="non-scaling-stroke"/></svg>"#
    )
}
fn card(label: &str, values: &[Option<f64>], warn: bool, description: &str) -> String {
    let valid: Vec<f64> = values.iter().flatten().copied().collect();
    let status = if warn { " hot" } else { "" };
    if valid.is_empty() {
        return format!("<section class='metric'><h3>{label}</h3><strong>—</strong><p>Unavailable</p></section>");
    }
    let average = percent(valid.iter().sum::<f64>() / valid.len() as f64);
    let peak = percent(valid.iter().copied().fold(0., f64::max));
    let plot = chart(values);
    format!("<section class='metric{status}'><h3>{label} · average</h3><strong>{average}</strong>{plot}<p>Peak {peak} {description}</p></section>")
}
fn ranking(r: &Report, cpu: bool) -> String {
    let mut apps: Vec<_> = r
        .stats
        .apps
        .iter()
        .filter_map(|(name, app)| {
            let value = if cpu {
                if r.stats.observed == 0 {
                    return None;
                }
                app.ticks
            } else {
                app.peak?
            };
            (value > 0).then_some((name, value))
        })
        .collect();
    apps.sort_by(|(x, a), (y, b)| b.cmp(a).then_with(|| x.cmp(y)));
    let mut list = String::new();
    for (name, n) in apps.into_iter().take(5) {
        let text = if cpu {
            format!(
                "{:.1}%",
                100. * (n.min(r.stats.observed) as f64) / r.stats.observed as f64
            )
        } else {
            size(n)
        };
        let _ = write!(list, "<li><span>{}</span><b>{text}</b></li>", escape(name));
    }
    if list.is_empty() {
        list.push_str("<li>No readable activity</li>")
    }
    list
}
pub fn render(r: &Report) -> String {
    let f = findings(r);
    let (title, reason, next) = f[0].advice();
    let mut html=String::from("<!doctype html><html lang='en'><head><meta charset='utf-8'><meta name='viewport' content='width=device-width,initial-scale=1'><meta http-equiv='Content-Security-Policy' content=\"default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'\"><title>PulseTrace · Computer check</title><style>");
    html.push_str(include_str!("pc.css"));
    html.push_str("</style></head><body><main><header><div class='brand'><svg viewBox='0 0 40 40' aria-hidden='true'><path d='M4 20H11L17 8L23 32L29 20H36' fill='none' stroke='currentColor' stroke-width='3.5' stroke-linejoin='round' stroke-linecap='round'/></svg>PulseTrace</div><span>Computer check</span></header>");
    if r.demo {
        html.push_str("<aside>Example report · Fictional readings. This file has not scanned your device.</aside>")
    }
    let _=write!(html,"<div class='meta'><span>{} &nbsp; / &nbsp; {} s sample</span><span>{}</span></div><article class='{}'><div class='eyebrow'>Main finding</div><h1>{title}</h1><p>{reason}</p><div class='next'><b>Try this first</b>{next}</div></article>",if r.demo{"Example"}else{host::OS},r.elapsed,utc(r.time),f[0].tone());
    let frames = &r.stats.frames;
    let cpu = frames.iter().map(|v| v.cpu).collect::<Vec<_>>();
    let ram = frames
        .iter()
        .map(|v| v.ram.map(Space::percent))
        .collect::<Vec<_>>();
    let ram_note = frames
        .iter()
        .find_map(|v| v.ram)
        .map(|s| format!("· {} usable RAM", size(s.total)))
        .unwrap_or_default();
    html.push_str("<h2>During the check</h2><div class='metrics'>");
    html.push_str(&card(
        "Processor",
        &cpu,
        f.contains(&Finding::Cpu),
        "· all cores",
    ));
    html.push_str(&card(
        "Memory in use",
        &ram,
        f.contains(&Finding::Ram),
        &ram_note,
    ));
    let diskclass = if f.contains(&Finding::Disk) {
        " hot"
    } else {
        ""
    };
    let _ = write!(
        html,
        "<section class='metric{diskclass}'><h3>Free space</h3>"
    );
    if let Some(d) = r.disk {
        let _=write!(html,"<strong>{}</strong><div class='capacity'><i style='width:{:.1}%'></i></div><p>{} used · {} total</p>",size(d.available),d.percent(),percent(d.percent()),size(d.total));
    } else {
        html.push_str("<strong>—</strong><p>Unavailable</p>")
    }
    html.push_str("</section></div>");
    let waits: Vec<_> = frames.iter().filter_map(|x| x.wait).collect();
    let mut note = String::new();
    if !waits.is_empty() {
        note = format!(
            " · Linux I/O wait averaged {:.1}%",
            waits.iter().sum::<f64>() / waits.len() as f64
        )
    }
    let _=write!(html,"<p class='fine'>Graphs run from first to last sample on a 0–100% scale. {}{note}. {} sampling gaps.</p>",if r.demo{"Example system drive"}else{host::VOLUME},r.stats.gaps);
    for extra in &f[1..] {
        let (t, b, a) = extra.advice();
        let _ = write!(
            html,
            "<section class='extra'><h3>{t}</h3><p>{b} {a}</p></section>"
        );
    }
    html.push_str("<h2>Apps using resources</h2>");
    if r.no_names {
        html.push_str("<section>App collection was off for this check.</section>")
    } else {
        let _=write!(html,"<div class='apps'><section><h3>Average share of total CPU</h3><ul>{}</ul></section><section><h3>Peak memory by name</h3><ul>{}</ul></section></div>",ranking(r,true),ranking(r,false));
        html.push_str("<p class='fine'>Only readable processes are included. Matching names are grouped. Shared memory may be counted more than once. A busy app may be working normally.</p>");
    }
    html.push_str("<h2>Recent incidents <small>Last 7 days</small></h2><section>");
    if r.no_history {
        html.push_str("<p>Event history was turned off.</p>")
    } else if !r.history.checked {
        html.push_str("<p>Event history unavailable. The log may be restricted, missing or slow to respond. Earlier crashes cannot be ruled out.</p>")
    } else {
        if r.history.partial {
            html.push_str("<p>Only part of the event history was accessible.</p>")
        }
        if r.history.events.is_empty() {
            html.push_str("<p>No matching incidents found in the available logs.</p>")
        }
        for event in &r.history.events {
            let (kind, advice) = event.kind.note();
            let _=write!(html,"<div class='incident'><time>{}</time><div><h3>{kind}</h3><p>{advice}</p></div></div>",utc(event.stamp));
        }
        html.push_str("<p class='fine'>Up to eight matching records. The log time can differ from the incident time. Multiple records can refer to one incident.</p>");
    }
    html.push_str("</section><details><summary>How to read this report</summary><p>A warning appears when CPU reaches 85%, memory use reaches 90%, or Linux I/O wait reaches 15% for at least 60% of samples. Space gets a warning below 2 GiB, or below both 10% and 20 GiB free. These rules are clues, not a hardware test. A frozen device can stop the scan itself.</p><p>To investigate an intermittent slowdown, run another check during normal use and compare it with one taken during the slowdown. Save this page as a PDF through your browser’s print menu if you need a copy.</p></details><footer>PulseTrace · Local report. Review app names and event times before sharing.</footer></main></body></html>");
    html
}
#[test]
fn utc_and_escaping() {
    assert_eq!(utc(0), "1970-01-01  00:00 UTC");
    assert_eq!(utc(1709164800), "2024-02-29  00:00 UTC");
    assert_eq!(escape("<b>&\""), "&lt;b&gt;&amp;&quot;");
}
