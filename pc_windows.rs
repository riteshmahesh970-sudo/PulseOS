//! Read-only Win32 counters. Every handle is short-lived and owned by one Handle.
use super::*;
use std::{
    ffi::c_void,
    mem::{size_of, zeroed},
    os::windows::ffi::OsStrExt,
    ptr::null,
};
pub const OS: &str = "Windows";
pub const VOLUME: &str = "Windows drive";
type H = *mut c_void;
#[repr(C)]
#[derive(Default, Copy, Clone)]
struct FileTime {
    lo: u32,
    hi: u32,
}
impl FileTime {
    fn value(self) -> u64 {
        (self.hi as u64) << 32 | self.lo as u64
    }
}
#[repr(C)]
struct Memory {
    size: u32,
    load: u32,
    total: u64,
    available: u64,
    rest: [u64; 5],
}
#[repr(C)]
struct Entry {
    size: u32,
    usage: u32,
    pid: u32,
    heap: usize,
    module: u32,
    threads: u32,
    parent: u32,
    priority: i32,
    flags: u32,
    name: [u16; 260],
}
#[repr(C)]
struct Counters {
    size: u32,
    faults: u32,
    peak: usize,
    working_set: usize,
    rest: [usize; 6],
}
#[link(name = "kernel32")]
extern "system" {
    fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
    fn GlobalMemoryStatusEx(status: *mut Memory) -> i32;
    fn GetDiskFreeSpaceExW(
        root: *const u16,
        available: *mut u64,
        total: *mut u64,
        free: *mut u64,
    ) -> i32;
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> H;
    fn Process32FirstW(handle: H, entry: *mut Entry) -> i32;
    fn Process32NextW(handle: H, entry: *mut Entry) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> H;
    fn GetProcessTimes(
        handle: H,
        start: *mut FileTime,
        stop: *mut FileTime,
        kernel: *mut FileTime,
        user: *mut FileTime,
    ) -> i32;
    fn CloseHandle(h: H) -> i32;
}
#[link(name = "psapi")]
extern "system" {
    fn GetProcessMemoryInfo(h: H, counters: *mut Counters, size: u32) -> i32;
}
#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(
        parent: H,
        verb: *const u16,
        file: *const u16,
        args: *const u16,
        dir: *const u16,
        show: i32,
    ) -> isize;
}
struct Handle(H);
impl Handle {
    fn take(h: H) -> Option<Self> {
        if h.is_null() || h as isize == -1 {
            None
        } else {
            Some(Self(h))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: take rejects null and INVALID_HANDLE_VALUE. Handles are never cloned.
        unsafe {
            CloseHandle(self.0);
        }
    }
}
fn wide(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain([0]).collect()
}
fn windows() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()))
}
fn process(e: &Entry) -> Option<Process> {
    if e.pid == 0 {
        return None;
    }
    // SAFETY: query-only handles, initialized FILETIMEs and the documented
    // PROCESS_MEMORY_COUNTERS layout. Protected/exited processes are skipped.
    unsafe {
        let h = Handle::take(OpenProcess(0x1000, 0, e.pid))?;
        let [mut start, mut stop, mut kernel, mut user] = [FileTime::default(); 4];
        if GetProcessTimes(h.0, &mut start, &mut stop, &mut kernel, &mut user) == 0 {
            return None;
        }
        let mut mem: Counters = zeroed();
        mem.size = size_of::<Counters>() as u32;
        let rss = (GetProcessMemoryInfo(h.0, &mut mem, size_of::<Counters>() as u32) != 0)
            .then_some(mem.working_set as u64);
        let n = e.name.iter().position(|c| *c == 0).unwrap_or(e.name.len());
        Some(Process {
            pid: e.pid,
            born: start.value(),
            name: String::from_utf16_lossy(&e.name[..n]),
            time: kernel.value() + user.value(),
            rss,
        })
    }
}
pub fn snapshot(names: bool) -> Snapshot {
    let [mut idle, mut kernel, mut user] = [FileTime::default(); 3];
    // SAFETY: the output pointers below are valid for their C layouts throughout
    // the calls. Enumeration does not request write or debugging privileges.
    unsafe {
        let ticks = if GetSystemTimes(&mut idle, &mut kernel, &mut user) != 0 {
            // Windows kernel time already includes the idle time.
            let total = kernel.value() + user.value();
            total.checked_sub(idle.value()).map(|busy| Ticks {
                total,
                busy,
                wait: None,
            })
        } else {
            None
        };
        let mut mem: Memory = zeroed();
        mem.size = size_of::<Memory>() as u32;
        let ram = if GlobalMemoryStatusEx(&mut mem) != 0 {
            Space::new(mem.available, mem.total)
        } else {
            None
        };
        let mut apps = vec![];
        if names {
            if let Some(snap) = Handle::take(CreateToolhelp32Snapshot(2, 0)) {
                let mut e: Entry = zeroed();
                e.size = size_of::<Entry>() as u32;
                let mut more = Process32FirstW(snap.0, &mut e);
                while more != 0 {
                    if let Some(p) = process(&e) {
                        apps.push(p)
                    }
                    more = Process32NextW(snap.0, &mut e);
                }
            }
        }
        Snapshot { ticks, ram, apps }
    }
}
pub fn disk() -> Option<Space> {
    let dir = wide(&windows());
    let (mut avail, mut total, mut free) = (0, 0, 0);
    // SAFETY: the Windows directory is NUL terminated and out parameters are u64.
    if unsafe { GetDiskFreeSpaceExW(dir.as_ptr(), &mut avail, &mut total, &mut free) } != 0 {
        Space::new(avail, total)
    } else {
        None
    }
}

// Fixed script, no interpolation of arguments. Return only type and UTC epoch,
// never machine names, event bodies, filenames, command lines or user identities.
const EVENTS: &str = r#"
$since = (Get-Date).AddDays(-7)
foreach ($log in @('System','Application')) {
  $ids = if ($log -eq 'System') { 41,1001,2004 } else { 1000,1002 }
  try {
    $events = Get-WinEvent -FilterHashtable @{LogName=$log;StartTime=$since;Id=$ids} -MaxEvents 120 -ErrorAction Stop
    foreach ($e in $events) {
      $key = "$($e.ProviderName)/$($e.Id)"
      $type = switch ($key) {
        'Microsoft-Windows-Kernel-Power/41' { 'restart' }
        'Microsoft-Windows-WER-SystemErrorReporting/1001' { 'bugcheck' }
        'Microsoft-Windows-Resource-Exhaustion-Detector/2004' { 'memory' }
        'Application Error/1000' { 'crash' }
        'Application Hang/1002' { 'hang' }
      }
      if ($type -and $e.TimeCreated) {
        $stamp = ([DateTimeOffset]$e.TimeCreated).ToUnixTimeSeconds()
        Write-Output "$stamp $type"
      }
    }
    Write-Output 'OK'
  } catch {
    if ($_.FullyQualifiedErrorId -like 'NoMatchingEventsFound*') { Write-Output 'OK' }
  }
}
"#;
fn parse_history(raw: &str) -> History {
    let mut h = History::default();
    let mut seen = 0;
    for line in raw.lines() {
        if line.trim() == "OK" {
            seen += 1;
            continue;
        }
        let Some((time, key)) = line.trim().split_once(' ') else {
            continue;
        };
        let Ok(stamp) = time.parse() else { continue };
        let kind = match key {
            "restart" => Kind::Reboot,
            "bugcheck" => Kind::Bugcheck,
            "memory" => Kind::Memory,
            "crash" => Kind::Crash,
            "hang" => Kind::Hang,
            _ => continue,
        };
        h.events.push(Event { stamp, kind });
    }
    h.checked = seen > 0;
    h.partial = seen == 1;
    h
}
pub fn history() -> History {
    let ps = windows().join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    query(
        Command::new(ps).args(["-NoProfile", "-NonInteractive", "-Command", EVENTS]),
        12,
    )
    .map(|s| parse_history(&s))
    .unwrap_or_default()
}
pub fn open(path: &Path) -> bool {
    let file = wide(path);
    let verb = wide(Path::new("open"));
    // SAFETY: the only file passed here is the newly written report with .html extension.
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            null(),
            null(),
            1,
        ) > 32
    }
}
#[test]
fn event_sources_are_distinct() {
    let h = parse_history("10 restart\r\n11 bugcheck\r\n15 hang\r\nOK\r\nOK\r\n");
    assert!(h.checked && !h.partial);
    assert_eq!(h.events[0].kind, Kind::Reboot);
    assert_eq!(h.events[1].kind, Kind::Bugcheck);
    assert!(parse_history("OK\n").partial);
    assert!(!parse_history("error").checked);
}
#[test]
#[cfg(target_pointer_width = "64")]
fn native_layouts() {
    assert_eq!(size_of::<Entry>(), 568);
    assert_eq!(size_of::<Memory>(), 64);
    assert_eq!(size_of::<Counters>(), 72);
}
