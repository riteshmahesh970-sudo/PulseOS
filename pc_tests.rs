use super::*;
fn normal() -> Report {
    let mut r = example(&options(std::iter::empty()).unwrap());
    r.stats.frames = (0..10)
        .map(|_| Frame {
            cpu: Some(30.),
            ram: Space::new(4 * GIB, 8 * GIB),
            wait: Some(0.),
        })
        .collect();
    r.history.events.clear();
    r
}
#[test]
fn counters_handle_resets_zero_and_idle() {
    let a = Ticks {
        busy: 10,
        total: 100,
        wait: Some(8),
    };
    let b = Ticks {
        busy: 35,
        total: 200,
        wait: Some(10),
    };
    assert_eq!(active(a, b), Some((100, 25., Some(2.))));
    assert!(active(b, a).is_none());
    assert!(active(a, a).is_none());
    assert!(Space::new(10, 9).is_none());
    assert!(Space::new(0, 0).is_none());
}
#[test]
fn needs_sustained_pressure() {
    let mut r = normal();
    for f in &mut r.stats.frames[..5] {
        f.cpu = Some(98.)
    }
    assert_eq!(pc_report::headline(&r), "No sustained pressure detected");
    r.stats.frames[5].cpu = Some(85.);
    assert_eq!(pc_report::headline(&r), "The processor stayed busy");
    for f in &mut r.stats.frames {
        f.ram = Space::new(GIB, 10 * GIB);
        f.wait = Some(20.)
    }
    assert_eq!(pc_report::headline(&r), "Memory stayed nearly full");
    let html = pc_report::render(&r);
    assert!(html.contains("processor stayed busy") && html.contains("long I/O waits"));
}
#[test]
fn disk_gaps_and_missing_data() {
    let mut r = normal();
    r.disk = Space::new(3 * GIB, 100 * GIB);
    assert!(pc_report::headline(&r).contains("low on space"));
    r.disk = Space::new(30 * GIB, 1000 * GIB);
    assert!(pc_report::headline(&r).contains("No sustained"));
    r.stats.gaps = 1;
    assert!(pc_report::headline(&r).contains("interrupted"));
    r.stats.gaps = 0;
    r.disk = None;
    assert!(pc_report::headline(&r).contains("missing"));
    r.stats.frames.clear();
    let html = pc_report::render(&r);
    assert!(html.contains("Unavailable") && !html.contains("NaN"));
}
#[test]
fn event_age_order_and_no_false_cause() {
    let mut r = normal();
    for n in [5u64, 900001, 604800, 1, 600] {
        r.history.events.push(Event {
            stamp: r.time - n,
            kind: Kind::Reboot,
        });
    }
    r.history.events.push(Event {
        stamp: r.time + 1,
        kind: Kind::Storage,
    });
    r.history.retain_recent(r.time);
    assert_eq!(r.history.events.len(), 4);
    assert_eq!(r.history.events[0].stamp, r.time - 1);
    assert!(pc_report::render(&r).contains("unclean shutdown"));
    assert!(pc_report::headline(&r).contains("Recent events"));
}
#[test]
fn private_reports_and_untrusted_app_names() {
    let mut r = normal();
    r.stats.apps.insert(
        "<img onerror='x'>&".into(),
        App {
            ticks: 101,
            peak: Some(1 << 20),
        },
    );
    let html = pc_report::render(&r);
    assert!(html.contains("&lt;img") && !html.contains("<img") && !html.contains("<script"));
    assert!(html.contains("default-src 'none'"));
    r.no_names = true;
    let private = pc_report::render(&r);
    assert!(!private.contains("onerror") && !private.contains("Music player"));
    assert!(private.contains("App collection was off"));
    r.no_history = true;
    assert!(pc_report::render(&r).contains("turned off"));
}
#[test]
fn pid_reuse_and_shared_names() {
    let mut s = Stats::default();
    let p = |id, born, time| Process {
        pid: id,
        born,
        name: "browser".into(),
        time,
        rss: Some(20),
    };
    let snap = |t, apps| Snapshot {
        ticks: Some(Ticks {
            total: t,
            busy: t,
            wait: None,
        }),
        ram: None,
        apps,
    };
    let a = snap(100, vec![p(1, 5, 10), p(2, 5, 20)]);
    let b = snap(200, vec![p(1, 8, 90), p(2, 5, 25)]);
    s.record(&a, &b, Duration::from_secs(3));
    assert_eq!(s.apps["browser"].ticks, 5);
    assert_eq!(s.apps["browser"].peak, Some(40));
    assert_eq!(s.gaps, 1);
}
#[test]
fn cli_rejects_invalid_inputs() {
    let parse = |s: &str| options(s.split_ascii_whitespace().map(str::to_string));
    for s in [
        "--seconds 4",
        "--seconds 301",
        "--output file.exe",
        "--duration 10",
        "--output",
        "--seconds bad",
    ] {
        assert!(parse(s).is_err(), "{s}");
    }
    let good = parse("--seconds 5 --private --no-open --no-history").unwrap();
    assert!(good.no_names && !good.open && good.no_history);
}
#[test]
fn existing_reports_survive() {
    let path = std::env::temp_dir().join(format!(
        "pulsetrace-{}-{}.html",
        epoch(),
        std::process::id()
    ));
    save(&path, "first").unwrap();
    assert!(save(&path, "second").is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "first");
    fs::remove_file(path).unwrap();
}
#[test]
fn real_os_counters() {
    let a = host::snapshot(false);
    assert!(a.apps.is_empty());
    thread::sleep(Duration::from_millis(450));
    let b = host::snapshot(true);
    assert!(b.ram.is_some());
    assert!(active(a.ticks.unwrap(), b.ticks.unwrap()).is_some());
    assert!(b
        .apps
        .iter()
        .any(|p| p.pid == std::process::id() && p.rss.is_some()));
    assert!(host::disk().is_some());
}
