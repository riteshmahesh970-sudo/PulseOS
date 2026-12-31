use crate::{machine::*, minilang::*, trace::*, vault::*};
fn run(src: &str) -> Trace {
    let c = compile(src).unwrap();
    let mut t = Trace::default();
    for e in simulate(&c.bytes) {
        t.append(e).unwrap()
    }
    t
}
fn db(t: &Trace) -> Vec<u8> {
    let mut v = MAGIC.to_vec();
    for &e in &t.events {
        v.extend(encode(e))
    }
    v
}
#[test]
fn braces_comments_and_nested_loops() {
    let t = run("task A{# skip\nrepeat 3 { repeat 2 {run 2} }}");
    assert_eq!(t.events.len(), 15);
    assert_eq!(t.state(), "complete");
}
#[test]
fn compile_errors_are_local() {
    for invalid in [
        "",
        "task A{}",
        "task a{lock 5}",
        "task A{run 0}",
        "task A{foo}",
        "task A{run 1}task A{run 1}",
        "task B{repeat 30{run 2}}",
        "task A{sleep 1",
        "task 1A{alloc 1}",
        "task a{alloc 256}",
        "task a{run 1} task b{run 1} task c{run 1} task d{run 1} task e{run 1}",
    ] {
        assert!(compile(invalid).is_err(), "{invalid}")
    }
    assert!(compile("task A {\n sleep 0 }")
        .err()
        .unwrap()
        .starts_with("Line 2"));
    assert!(compile(&"x".repeat(8193)).is_err());
}
#[test]
fn deadlock_requires_edges() {
    let t = run(include_str!("deadlock.mini"));
    assert_eq!(t.cycle, [1, 2, 1]);
    assert_eq!(run("task One{lock 1 lock 1}").cycle, [1, 1]);
    let t = run("task A{lock 1 lock 2} task B{lock 2 lock 3} task C{lock 3 lock 1}");
    assert_eq!(t.cycle, [1, 2, 3, 1]);
    assert!(Trace::read(b"P12 0 0 0 0 2 0\nP12 1 1 0 11 1 0").is_err());
}
#[test]
fn lock_handoff_is_not_deadlock() {
    let t = run("task A{lock 2 sleep 2} task B{lock 2 unlock 2}");
    assert_eq!(t.waits, 1);
    assert_eq!(t.state(), "complete");
    assert!(t.cycle.is_empty())
}
#[test]
fn page_ownership_and_transactional_oom() {
    assert_eq!(run("task A{alloc 1}task B{free 1}").state(), "fault");
    assert_eq!(run("task A{unlock 1}").state(), "fault");
    let t = run("task A{alloc 15 alloc 2}");
    assert_eq!(t.state(), "exhausted");
    assert_eq!(t.peak, 15);
    assert_eq!(
        run("task A{repeat 4{alloc 16 free 16}}").state(),
        "complete"
    )
}
#[test]
fn sleep_and_timeout() {
    let t = run("task A{sleep 255 sleep 255 sleep 5}");
    assert_eq!(t.state(), "timeout");
    assert_eq!(t.events.last().unwrap().tick, 512);
    assert_eq!(run("task A{sleep 1 run 1}").events[3].tick, 3)
}
#[test]
fn crc_vector_and_recovery() {
    assert_eq!(crc(b"123456789"), 0xcbf43926);
    let t = run(include_str!("healthy.mini"));
    let raw = db(&t);
    for n in 1..12 {
        let tail = &raw[..raw.len() - n];
        assert!(open(tail, false).is_err());
        let recovered = open(tail, true).unwrap();
        assert_eq!(recovered.state(), "incomplete");
        assert_eq!(recovered.events, t.events[..t.events.len() - 1])
    }
    for i in 0..raw.len() {
        let mut damaged = raw.clone();
        damaged[i] ^= 1;
        assert!(open(&damaged, true).is_err(), "byte {i}")
    }
}
#[test]
fn validates_serial() {
    for invalid in [
        "",
        "P12 0 0 0 0 0 0",
        "P12 0 0 0 0 1 0 x",
        "x",
        "P12 0 0 0 0 1 0\nP12 2 1 1 1 1 0",
        "P12 0 0 0 0 1 0\nP12 1 1 1 2 1 2",
    ] {
        assert!(decode(invalid.as_bytes()).is_err())
    }
    let mut raw = db(&run("task A{panic 8}"));
    raw.extend(encode(Event {
        seq: 2,
        tick: 2,
        task: 1,
        kind: RUN,
        arg: 1,
        used: 0,
    }));
    assert!(open(&raw, false).is_err())
}
#[test]
fn reopens_and_indexes() {
    let t = run(include_str!("healthy.mini"));
    let v = open(&db(&t), false).unwrap();
    assert_eq!(t.events, v.events);
    let ix = Index::new(&v);
    assert_eq!(
        ix.range(10, Some(2)),
        v.events
            .iter()
            .filter(|e| e.task == 2 && e.tick >= 10)
            .collect::<Vec<_>>()
    );
    assert!(ix.range(513, None).is_empty())
}
#[test]
fn deterministic_programs_stay_bounded() {
    let mut seed = 12u32;
    for _ in 0..500 {
        let mut code = String::new();
        for id in 1..=4 {
            code.push_str(&format!("task T{id} {{ "));
            for _ in 0..12 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                code.push_str(
                    [
                        "run 1 ",
                        "lock 2 ",
                        "alloc 2 ",
                        "sleep 13 ",
                        "lock 1 ",
                        "sleep 255 ",
                        "run 2 ",
                    ][(seed as usize >> 8) % 7],
                )
            }
            code.push('}');
        }
        let t = run(&code);
        assert!(t.events.len() <= 514);
        assert_eq!(db(&t), db(&run(&code)));
        assert_ne!(t.state(), "incomplete")
    }
}
