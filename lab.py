"""Build the BIOS guest and run reproducible PulseOS experiments."""
import argparse
import hashlib
import json
import os
import shutil
import subprocess as sp
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent
OUT = ROOT / "out"
PULSE = ROOT / "target/release/pulse"
OUT.mkdir(exist_ok=True)


def run(*args, **kw):
    return sp.run(args, cwd=ROOT, check=True, **kw)


def kernel():
    run("as", "--64", "boot.S", "-o", "out/boot.o")
    run("ld", "-m", "elf_x86_64", "-Ttext", "0x7c00", "--oformat", "binary",
        "-e", "_start", "out/boot.o", "-o", "out/boot.bin")
    run("rustc", "kernel.rs", "--edition=2021", "--target=x86_64-unknown-none",
        "-Copt-level=s", "-Cpanic=abort", "-Crelocation-model=static",
        "-Clink-arg=-Tkernel.ld", "-Clink-arg=--build-id=none", "-o", "out/kernel.elf")
    run("objcopy", "-O", "binary", "out/kernel.elf", "out/kernel.bin")


def image(code, dest):
    boot = (OUT / "boot.bin").read_bytes()
    body = (OUT / "kernel.bin").read_bytes()
    if len(boot) != 512 or boot[510:] != b"\x55\xaa" or len(body) > 95 * 512:
        raise ValueError("invalid boot or kernel size")
    if len(code) != 388 or code[:4] != b"M12!":
        raise ValueError("invalid MiniLang bytecode")
    dest.write_bytes((boot + body.ljust(95 * 512, b"\0") + code).ljust(1024**2, b"\0"))


def qemu(img):
    return ["qemu-system-x86_64", "-accel", "tcg", "-m", "32M", "-display", "none",
            "-vga", "none", "-net", "none", "-monitor", "none", "-serial", "stdio",
            "-no-reboot", "-snapshot",
            "-device", "isa-debug-exit,iobase=0xf4,iosize=0x04",
            "-drive", f"format=raw,file={img}"]

CASES = {"healthy": "complete", "deadlock": "deadlock", "pressure": "exhausted",
         "panic": "panic", "stall": "complete", "fault": "fault"}


def wasm():
    run("rustc", "wasm.rs", "--edition=2021", "--target=wasm32-unknown-unknown",
        "--crate-type=cdylib", "-Copt-level=z", "-Cpanic=abort", "-Cstrip=symbols",
        "-o", "out/pulse.wasm")


def build():
    run("cargo", "build", "--release", "--locked", "--offline")
    kernel()
    wasm()


def execute(script, base, live=False, check_blood=False):
    from tempfile import TemporaryDirectory
    with TemporaryDirectory(dir=OUT) as folder:
        tmp = Path(folder)
        code = tmp / "program.bin"
        run(PULSE, "compile", script, code, stderr=sp.PIPE)
        img = tmp / "machine.img"
        image(code.read_bytes(), img)
        db = tmp / "run.vdb"
        with sp.Popen(qemu(img), stdout=sp.PIPE) as guest:
            try:
                with sp.Popen([PULSE, "record", db, tmp / "raw.log"], stdin=guest.stdout, stdout=sp.PIPE,
                              env=dict(os.environ, **({"PULSE_LIVE": "1"} if live else {}))) as monitor:
                    try:
                        guest.stdout.close()
                        summary, _ = monitor.communicate(timeout=15)
                        status = guest.wait(timeout=5)
                    finally:
                        if monitor.poll() is None:
                            monitor.kill()
            finally:
                if guest.poll() is None:
                    guest.kill()
        if monitor.returncode or status not in (33, 37):
            raise RuntimeError(f"guest exit {status}, monitor exit {monitor.returncode}")
        report = json.loads(summary)
        if (status == 37) != (report["state"] == "panic"):
            raise RuntimeError("guest panic and trace disagree")
        serial = (tmp / "raw.log").read_bytes()
        if serial != run(PULSE, "query", db, capture_output=True).stdout:
            raise RuntimeError("VaultDB differs from raw serial input")
        predicted = run(PULSE, "sim", script, capture_output=True).stdout
        if serial != predicted:
            raise RuntimeError("guest and simulator disagree")
        if check_blood:
            verify_blood(serial, report)
        # Publish only completed, checked captures.
        (base.with_suffix(".log")).write_bytes(serial)
        shutil.copyfile(db, base.with_suffix(".vdb"))
        shutil.copyfile(img, base.with_suffix(".img"))
        return report


def verify_blood(serial, report):
    result = run("blood", "run", "pulsecheck.blood", input=serial, capture_output=True)
    last = report["events"][-1]
    totals = [len(report["events"]), last[1], report["peak"], report["waits"], last[3]]
    if list(map(int, result.stdout.split())) != totals:
        raise RuntimeError("Blood/Rust trace disagreement")


def captures(blood=True):
    fixtures = {}
    for name, expected in CASES.items():
        script = ROOT / f"{name}.mini"
        report = execute(script, OUT / name, check_blood=blood)
        if report["state"] != expected:
            raise RuntimeError(f"{name} expected {expected}, saw {report['state']}")
        fixtures[name] = {"source": script.read_text(), "log": (OUT / f"{name}.log").read_text()}
        print(name, report["state"], len(report["events"]), "events", report["cycle"], flush=True)
    return fixtures


def training_program(seed):
    pages = 1 + (seed % 4)
    steps = 2 + (seed % 5)
    pause = 1 + ((seed // 2) % 4)
    # Include both low contention and three-way hand-offs in the baseline.
    if 12 <= seed < 24 or seed >= 28:
        return (f"task Producer {{ alloc {pages} lock 1 run {steps} unlock 1 sleep {pause} free {pages} }}\n"
                f"task Consumer {{ alloc 1 lock 1 run {1 + seed % 3} unlock 1 free 1 }}\n"
                f"task Writer {{ alloc 1 lock 1 run 1 unlock 1 sleep {1 + seed % 4} free 1 }}\n")
    return (f"task Loader {{ alloc {pages} lock 1 run {steps} unlock 1 sleep {pause} free {pages} }}\n"
            f"task Cache {{ alloc 2 sleep {1 + seed % 7} lock 1 run 2 unlock 1 free 2 }}\n")


def train():
    from diagnose import fit, score
    reports = []
    for i in range(32):
        script = OUT / "baseline.mini"
        script.write_text(training_program(i))
        report = execute(script, OUT / "baseline")
        if report["state"] != "complete":
            raise RuntimeError("unexpected training failure")
        reports.append(report)
    model = fit(reports[:24])
    test = reports[24:]
    flagged = [score(r, model) > model["threshold"] for r in test]
    model["heldout"] = {"normal": len(test), "flagged": sum(flagged)}
    print("baseline", model, flush=True)
    return model


def fixtures(write=False, blood=True):
    result = {"cases": captures(blood), "model": train()}
    path = ROOT / "captures.json"
    data = json.dumps(result, indent=2) + "\n"
    if write:
        path.write_text(data)
    elif data != path.read_text():
        raise RuntimeError("captures differ. Inspect guest and model before regenerating.")


def diagnose(path, model_name=None):
    import diagnose as d
    import http.client
    report = json.loads(run(PULSE, "report", path, capture_output=True).stdout)
    model = json.loads((ROOT / "captures.json").read_text())["model"]
    facts = d.evidence(report, model)
    print(json.dumps(facts, indent=2))
    print(d.explain(facts))
    if model_name:
        try:
            print("Local model suggestion (unverified)")
            print(d.ask_ollama(facts, model_name))
        except (OSError, ValueError, http.client.HTTPException) as e:
            print("Model unavailable. Kept the trace-based explanation.", e, file=sys.stderr)


def bundle(dest):
    """Package portable outputs only. The separate, locally signed APK varies."""
    import zipfile
    files = {"PulseOS.html": ROOT / "dist/index.html",
             "PulseOS.wasm": OUT / "pulse.wasm"}
    for name in CASES:
        for ext in ("img", "log", "vdb"):
            key = f"{name}.{ext}"
            files["runs/" + key] = OUT / key
    source = run("git", "ls-files", "-z", capture_output=True).stdout.decode().split("\0")
    if "kernel.rs" not in source or "README.md" not in source:
        raise RuntimeError("build releases in a checked-out source repository")
    for name in filter(None, source):
        files["source/" + name] = ROOT / name
    payload = {name: path.read_bytes() for name, path in sorted(files.items())}
    payload["SHA256SUMS"] = "".join(hashlib.sha256(data).hexdigest() + "  " + name + "\n"
                                      for name, data in payload.items()).encode()
    with zipfile.ZipFile(dest, "w") as z:
        for name, data in payload.items():
            info = zipfile.ZipInfo(name, date_time=(2026, 1, 1, 0, 0, 0))
            info.external_attr = 0o100644 << 16
            z.writestr(info, data, compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)
    print(dest.name, hashlib.sha256(dest.read_bytes()).hexdigest(), flush=True)


def verify():
    build()
    run("rustfmt", "--edition", "2021", "--check", "main.rs", "wasm.rs", "kernel.rs")
    run("cargo", "test", "--locked", "--offline")
    fixtures()
    run("npm", "run", "check")
    run(PULSE, "bench", "out/healthy.vdb")


def release():
    verify()
    first = ROOT / "dist/PulseOS-v12.zip"
    bundle(first)
    # Recompile, recapture all shipped guests and rebuild HTML before comparing.
    kernel()
    wasm()
    captures()
    run("npm", "run", "build")
    second = OUT / "replica.zip"
    bundle(second)
    if first.read_bytes() != second.read_bytes():
        raise RuntimeError("portable releases differ")
    print("Portable releases match byte for byte.")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    cmd = p.add_subparsers(dest="action", required=True)
    for name in ["build", "fixtures", "verify", "release", "bench"]:
        cmd.add_parser(name)
    capture = cmd.add_parser("run", help="boot a new workload in QEMU")
    capture.add_argument("script", type=Path)
    capture.add_argument("--blood", action="store_true", help="also check totals with Blood")
    capture.add_argument("--live", action="store_true", help="print events as they arrive")
    capture.add_argument("--output", type=Path, help="new folder for image, log and database")
    explain = cmd.add_parser("explain")
    explain.add_argument("file", type=Path)
    explain.add_argument("--ollama", metavar="LOCAL_MODEL")
    args = p.parse_args()
    if args.action == "verify":
        verify()
    elif args.action == "release":
        release()
    elif args.action == "explain":
        run("cargo", "build", "--release", "--locked", "--offline")
        diagnose(args.file.resolve(), args.ollama)
    else:
        build()
        if args.action == "fixtures":
            fixtures(write=True)
        elif args.action == "bench":
            execute(ROOT / "healthy.mini", OUT / "healthy")
            run(PULSE, "bench", OUT / "healthy.vdb")
        elif args.action == "run":
            from tempfile import mkdtemp
            folder = args.output
            if folder is None:
                folder = Path(mkdtemp(dir=OUT, prefix="session-"))
            else:
                folder = folder.resolve()
                folder.mkdir(parents=True, exist_ok=False)
            execute(args.script.resolve(), folder / "trace", args.live, args.blood)
            print("Capture saved in", folder)
            diagnose(folder / "trace.vdb")


if __name__ == "__main__":
    try:
        main()
    except sp.CalledProcessError as ex:
        if ex.stderr:
            print(ex.stderr.decode(errors="replace"), file=sys.stderr)
        sys.exit(str(ex))
    except (RuntimeError, OSError, ValueError, sp.TimeoutExpired) as ex:
        sys.exit(str(ex))
