<div align="center">

# PulseOS

**Check why your computer slowed down, or investigate a deadlock in a tiny Rust operating system.**

[![Desktop](https://github.com/riteshmahesh970-sudo/PulseOS/actions/workflows/desktop.yml/badge.svg)](https://github.com/riteshmahesh970-sudo/PulseOS/actions/workflows/desktop.yml)
[![Verify PulseOS](https://github.com/riteshmahesh970-sudo/PulseOS/actions/workflows/verify.yml/badge.svg)](https://github.com/riteshmahesh970-sudo/PulseOS/actions/workflows/verify.yml)
![Version](https://img.shields.io/badge/version-12.1-9bebbe)
![Kernel](https://img.shields.io/badge/kernel-Rust%20no__std-ffb27f)
![Language](https://img.shields.io/badge/trace%20checker-Blood%200.0.28-bdcaff)
![Runtime](https://img.shields.io/badge/runtime-offline-9bebbe)

[**Check my computer**](#check-a-real-computer) · [Offline kernel studio](https://github.com/riteshmahesh970-sudo/PulseOS/raw/refs/heads/main/PulseOS.html) · [First experiment](#first-experiment) · [Boot in QEMU](#boot-in-qemu) · [MiniLang](#minilang) · [Tests](#verification-and-limits)

</div>

## Check a real computer

**PulseTrace Desktop** samples the computer you run it on. You get an offline report with a main finding, a suggested next step, resource graphs, the busiest visible apps, and recent incident times. No administrator access, Python, Rust, account or API key is needed to run a packaged build.

[Windows x64 download](https://github.com/riteshmahesh970-sudo/PulseOS/releases/download/v12.1.0/PulseTrace.exe) · [Linux x64 download](https://github.com/riteshmahesh970-sudo/PulseOS/releases/download/v12.1.0/pulsetrace-linux-x64) · [Example report](https://github.com/riteshmahesh970-sudo/PulseOS/releases/download/v12.1.0/PulseTrace-example.html) · [Checksums](https://github.com/riteshmahesh970-sudo/PulseOS/releases/download/v12.1.0/SHA256SUMS.txt)

### Windows 10 and 11

1. Download **PulseTrace.exe** on the PC that feels slow. This preview is unsigned. If your device policy blocks it, use an approved build from source.
2. Double-click it during the slowdown. Continue using the PC for 15 seconds, then allow a few more seconds for the event log check.
3. Read **Try this first** in the report that opens in your browser. Reports are saved in the PulseTrace folder under your Windows user profile. Repeat the check after one change to see whether the readings improve.

### Linux

Run these commands from your download folder. The report opens in the default browser if available. On a server use `--no-open`.

```bash
chmod +x pulsetrace-linux-x64
./pulsetrace-linux-x64
```

### More control

Use the same options with either binary. The following example runs from PowerShell in the download folder, skips app names and event logs, then saves a new report without opening it.

```powershell
.\PulseTrace.exe --seconds 60 --private --no-history --no-open --output check.html
```

| Option | Effect |
| --- | --- |
| `--seconds 5` to `--seconds 300` | Change the observation period. Default is 15 seconds |
| `--private` | Skip process enumeration, including names |
| `--no-history` | Skip recent system and application events |
| `--no-open` | Only save the HTML file. The default folder is `~/PulseTrace` |
| `--output NEW.html` | Write to a new file. An existing file will never be replaced |
| `--demo` | Create a clearly labeled fictional report without collecting data |

### What the report can tell you

- **Slowness** — Sample total CPU, available physical memory, visible process time and resident memory about once per second. Check space on the system drive once. Group processes by executable name and flag sustained pressure. Linux also reports approximate I/O wait.
- **Freezes** — Look for sampling gaps over 2.5 seconds, Windows application hangs and Linux blocked-task or lockup records. Sleep or a slow measurement can also cause gaps.
- **Crashes** — Read up to eight matching records from the last seven days. On Windows, a fixed PowerShell query reads the System and Application logs for unexpected restarts, bug checks, resource exhaustion, hangs and app errors. On Linux, a local journal query looks for memory kills, storage errors, lockups and core dumps. Log access and retention vary. An unexpected restart alone cannot identify the cause.
- **Privacy** — No telemetry, remote analysis or persistent agent. The report can include app names and UTC event times. Review it before sharing. No raw event messages, command lines, process paths or account names are included deliberately. Some process names may contain personal text. The scanner leaves apps and system settings alone.
- **Limits** — These are screening rules, not proof of hardware failure. A hard freeze or reboot can interrupt the scan before a report is saved. The scanner cannot read another computer from a phone, recover unsaved work or analyze a crash dump. The phone studio remains a simulator for the lab below.

Warnings require CPU at or above 85%, RAM use at or above 90%, or Linux I/O wait at or above 15% in at least 60% of samples. Space warnings require less than 2 GiB free, or less than both 10% and 20 GiB free. Process memory can double-count shared pages. CPU percentages cover all measured cores. Protected and short-lived processes may be missing.

### Build the desktop tool from source

Only Rust 1.88 and a native linker are needed on Linux or Windows. The desktop binary uses the standard library and local operating system facilities. It is separate from the BIOS guest.

```bash
cargo test --locked --offline --bin pulsetrace
cargo run --release --locked --offline --bin pulsetrace -- --seconds 15
```

The [desktop workflow](.github/workflows/desktop.yml) runs native tests and live checks on Windows and Ubuntu. It publishes binaries to Actions without uploading host reports.

---

## PulseOS systems lab


PulseOS is an educational x86-64 micro-OS and a trace lab. Use it to investigate circular waits, page exhaustion and deliberate crashes in small programs you can change. Everything runs locally after setup. The six included traces were captured from the Rust kernel in QEMU.

## First experiment

Open **PulseOS.html** in a current browser with WebAssembly enabled. The file includes the compiler, traces, fonts and dashboard. No server, sign-in or model is needed.

1. Select **Deadlock** and press play. At tick 21, Index requests lock 2 while Cache holds it. At tick 22, Cache requests lock 1 while Index holds it.
2. Select either task in the cycle to jump to its wait. Writer exits at tick 25. The scheduler stops at tick 26.
3. Choose **Edit in MiniLang**. In Cache, change the acquisition order to 1 then 2, and unlock 2 then 1. Press **Run simulation**. The repaired program finishes with a temporary wait and no cycle.
4. Save the program as a `.mini` file. Export events as a serial log or a VaultDB file and reopen them with **Import**. Traces use numeric task IDs, so keep the program for its names.

The studio labels the source of each run. **QEMU capture** replays a guest recording. **Wasm simulation** executes the same scheduling code with simulated page markers. **Imported trace** reads a local file. Browser runs cannot boot or control your device.

### What the six workloads reveal

| Program | Guest outcome | Events | Final tick | Peak task RAM |
| --- | --- | ---: | ---: | ---: |
| [healthy.mini](healthy.mini) | Three tasks finish | 47 | 45 | 24 KiB |
| [deadlock.mini](deadlock.mini) | Index → Cache → Index | 27 | 26 | 24 KiB |
| [pressure.mini](pressure.mini) | Two pages requested with one free | 48 | 47 | 60 KiB |
| [panic.mini](panic.mini) | Deliberate panic 42 | 29 | 28 | 20 KiB |
| [stall.mini](stall.mini) | Long idle interval, then clean exit | 25 | 63 | 12 KiB |
| [fault.mini](fault.mini) | Writer tries to release unowned pages | 13 | 12 | 20 KiB |

Ticks measure scheduler time. RAM refers to the 16-page task pool. Regenerate these observations with `python lab.py verify`.

## Architecture

```mermaid
flowchart TD
  A["MiniLang source"] --> B["Rust compiler"]
  B --> C["BIOS image in QEMU"]
  B --> D["Native or Wasm simulation"]
  C --> E["Rust scheduler and physical frames"]
  E --> F["COM1 serial trace"]
  F --> G["Blood totals check"]
  F --> H["PulseTrace and VaultDB"]
  D --> I["Trace comparison"]
  H --> I
  H --> J["Python baseline and optional Ollama"]
  I --> K["React replay studio"]
  J --> K
```

| V12 component | Where it runs | What it does |
| --- | --- | --- |
| [Boot](boot.S) and [kernel](kernel.rs) | BIOS guest | Enter long mode, identity-map 2 MiB, initialize COM1 and exercise physical pages |
| [Scheduler](machine.rs) | Guest, CLI and browser | Cooperative round robin, sleeps, four locks, ownership checks and automatic cleanup |
| [MiniLang](minilang.rs) | CLI and browser | Compile bounded workloads to a 388-byte program with line-numbered errors |
| [PulseTrace](trace.rs) | CLI and browser | Validate records, reconstruct the wait graph and find lock cycles |
| [VaultDB](vault.rs) | Host and browser | Encode frames, check CRC32 and reload captures. The CLI also indexes ticks and tasks |
| [Blood](pulsecheck.blood) | Host | Independently read serial logs and check counts, final tick, peak pages, waits and terminal opcode |
| [Diagnosis](diagnose.py) | Host | Explain evidence and fit a small nearest-neighbour baseline. Optional loopback Ollama commentary |
| [Studio](App.jsx) | Browser and Android | Edit, replay, filter events and inspect RAM. The Rust engine runs in [WebAssembly](wasm.rs) |
| [Lab runner](lab.py) | Host and CI | Build images, compare executions, run checks and package the portable release |

## Boot in QEMU

Use Linux x86-64, Python 3.12, GNU binutils and stable Rust 1.88. The emulator uses software translation with networking disabled. There is no KVM requirement. Run commands in the repository root.

```bash
sudo apt-get update
sudo apt-get install -y qemu-system-x86 seabios binutils clang lld curl build-essential
rustup toolchain install 1.88.0 --profile minimal --component rustfmt --target x86_64-unknown-none,wasm32-unknown-unknown
rustup override set 1.88.0
python3 lab.py run deadlock.mini --live --output my-run
target/release/pulse query my-run/trace.vdb 21 1
python3 lab.py explain my-run/trace.vdb
```

Use a new output directory or omit `--output` for a fresh directory under `out/`. Each run writes a raw BIOS image, original serial log and validated database. `--live` prints each accepted event. The harness expects QEMU debug-exit code 33 for a normal stop and 37 for a deliberate panic. Use these images only with the provided virtual machine configuration.

For a quick native simulation, a Rust host toolchain alone is sufficient.

```bash
cargo test --offline --locked
cargo run --offline -- sim deadlock.mini
```

### Blood and the full lab

Install Node.js 24 and npm. The helper downloads the pinned Linux x86-64 Blood 0.0.28 release and checks its SHA-256 before unpacking into a new directory. Blood is experimental, so the host checker stays separate from the kernel.

```bash
bash install-blood.sh "$HOME/pulse-blood-0.0.28"
export PATH="$HOME/pulse-blood-0.0.28:$PATH"
npm ci
python3 lab.py run pressure.mini --live --blood
blood run pulsecheck.blood -- my-run/trace.log
python3 lab.py verify
python3 lab.py release
```

The Python code uses only the standard library. The Rust crate has no third-party dependencies. To rebuild just the studio once the toolchains and npm packages are installed, run `python3 lab.py build` then `npm run build`. Open `dist/index.html`. The root HTML is a convenience snapshot for the published version.

## MiniLang

MiniLang is a small workload language designed for this project. It has named tasks, comments, integer arguments and nested repeats.

```text
task Reader {
  repeat 3 {
    alloc 2
    lock 1
    run 2
    unlock 1
    free 2
    sleep 3
  }
}
task Writer {
  lock 1
  run 3
  unlock 1
}
```

| Instruction | Meaning |
| --- | --- |
| `run N` | Expand into N scheduled work steps, 1–47 |
| `alloc N`, `free N` | Request or return 1–64 pages. The pool has 16 pages of 4 KiB. Larger requests let you exercise failure paths |
| `sleep N` | Skip 1–255 logical ticks |
| `lock N`, `unlock N` | Acquire or release lock 1–4. A blocked task retries when the lock is free |
| `panic N` | Trigger a deliberate panic with code 1–255 |
| `repeat N { … }` | Expand a block 1–47 times, up to four levels deep |
| `# text` | Comment through the end of the line |

Use up to 4 tasks, 47 expanded instructions per task, 8 KiB of source and 512 ticks. Identifiers start with an ASCII letter and contain up to 20 letters, digits or underscores. Exiting releases a task's pages and locks. The scheduler advances logical time over idle periods.

## Storage and recovery

Serial rows use `P12 sequence tick task opcode argument pages_in_use`. Task 0 belongs to the kernel. [machine.rs](machine.rs) defines opcodes. A wait encodes `10 × lock + owner`. VaultDB stores one run per file with an eight-byte header and 12-byte little-endian frames. Each frame contains two 16-bit counters, four one-byte fields and a CRC32.

```bash
target/release/pulse record fresh.vdb < my-run/trace.log
target/release/pulse report fresh.vdb
target/release/pulse query fresh.vdb 20
target/release/pulse salvage interrupted.vdb recovered.vdb
python3 lab.py bench
```

The recorder syncs each accepted frame. Salvage copies a valid prefix to a **new** file and can drop a short last frame. It refuses damaged complete frames. A missing terminal record remains incomplete. CRC checks help identify accidental corruption. They provide no authenticity, confidentiality or protection against deliberate edits. VaultDB is a small single-writer trace store.

## Diagnostics

The model compares peak pages, lock waits and longest idle interval with 24 synthetic healthy QEMU runs. It normalizes by training ranges and uses a leave-one-out threshold. Eight separate synthetic healthy checks produced zero warnings. The separate three-task healthy demo still triggers a warning. The panic demo falls within the baseline. These cases show why the studio reports recorded events and baseline distance separately. No real-world accuracy is claimed.

For optional commentary, run `python3 lab.py explain my-run/trace.vdb --ollama LOCAL_MODEL_NAME` with an already installed model. Only a numeric summary and outcome go to the local service at `127.0.0.1:11434`. The default path makes no request. Suggestions are unverified text and never execute commands.

### Android

The Android preview wraps the offline studio in a WebView. It uses a system file picker and declares no Internet permission. Build after generating `dist/index.html` using JDK 17, Android SDK platform 35 and build-tools 35.0.0.

```bash
bash android.sh
```

The output is `dist/PulseOS.apk`. The default preview key is disposable. Rebuilding creates a different signing identity unless you supply your own `PULSE_KEYSTORE` and `PULSE_PASSWORD`. Keep signing material outside this repository. Android 9 or newer with an up-to-date WebView is required.

## Verification and limits

- Run `python3 lab.py verify` to test the compiler and scheduler, compare serial bytes with native simulation and VaultDB, run the independent Blood checks, regenerate the baseline, compare Wasm with captures, and exercise the UI and recovery tests.
- Run `python3 lab.py release` in a Git checkout to rebuild the guest images, Wasm and HTML twice. The two portable ZIPs must match byte for byte on the same toolchain. The signing key, native host executable and APK are excluded. Extract the ZIP and run `sha256sum -c SHA256SUMS` inside it.
- The benchmark measures in-memory decoding and validation of a 47-event trace, excluding disk, guest boot and rendering. It prints elapsed time on your machine.
- This is a teaching kernel. It has no user-mode isolation, preemptive context switching, hardware drivers beyond the boot/serial experiment, general-purpose filesystem or production security guarantees. A panic is an intentional stop, and replay shows events rather than a full memory dump.
- [CI](.github/workflows/verify.yml) builds and checks the portable package and Android preview. The offline HTML contains the bundled dependency notices.
