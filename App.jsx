import React, { useState, useRef, useEffect } from "react";
import { createRoot } from "react-dom/client";
import {
  Activity,
  BookOpen,
  FileCode2,
  Upload,
  Download,
  Play,
  Pause,
  StepBack,
  StepForward,
  RotateCcw,
  ArrowRight,
  Check,
  TriangleAlert,
  Terminal,
  MemoryStick,
  Layers3,
  PanelTop,
  ArrowUpRight,
  ChevronDown,
  ScanLine,
  GitFork,
  Cpu,
  DatabaseZap,
  Timer,
  FileWarning,
  SquareActivity,
} from "lucide-react";
import {
  loadEngine,
  bytes,
  cases,
  capture,
  model,
  distance,
  operations,
  label,
  describe,
  finding,
  serial,
} from "./engine.mjs";

const scenarios = [
  ["healthy", "Healthy", Activity],
  ["deadlock", "Deadlock", GitFork],
  ["pressure", "Memory", MemoryStick],
  ["panic", "Panic", TriangleAlert],
  ["stall", "Idle gap", Timer],
  ["fault", "Fault", FileWarning],
];
const colors = ["#abb5be", "#96e7bd", "#9db8ff", "#efb077", "#ddafff"];
const pad = (x) => String(x).padStart(2, "0");
function save(name, input) {
  const b = bytes(input);
  if (window.PulseFiles) {
    window.PulseFiles.save(name, btoa(String.fromCharCode(...b)));
    return;
  }
  const a = document.createElement("a");
  a.href = URL.createObjectURL(
    new Blob([b], { type: "application/octet-stream" }),
  );
  a.download = name;
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(a.href), 30000);
}
function Timeline({ r, pos, seek, playing, setPlaying, rate, setRate }) {
  const es = r.events,
    cur = es[pos],
    last = es.length - 1,
    end = Math.max(es[last][1] + 1, 2);
  const tasks = Array.from({ length: es[0][4] }, (_, i) => i + 1);
  const pageY = (p) => 53 - p * 3;
  const path =
    es
      .map((e, i) => (i ? " H" + e[1] + " V" + pageY(e[5]) : "M0 53"))
      .join("") +
    " H" +
    end;
  const bars = Array.from({ length: 6 }, (_, i) =>
    Math.round(((end - 1) * i) / 5),
  ).filter((v, i, a) => !i || v > a[i - 1]);
  const go = (e) => {
    let box = e.currentTarget.getBoundingClientRect();
    const tick = Math.max(
      0,
      Math.min(end - 1, Math.floor(((e.clientX - box.left) / box.width) * end)),
    );
    let i = last;
    while (i && es[i][1] > tick) i--;
    seek(i);
  };
  return (
    <section className="card timeline">
      <div className="heading">
        <h2>
          <SquareActivity />
          Execution timeline
        </h2>
        <span className="mono right">
          TICK {pad(cur[1])} / {pad(es[last][1])}
        </span>
      </div>
      <div className="scope">
        <div className="names">
          <span className="ruler">TASK</span>
          {tasks.map((t) => (
            <div key={t} title={label(r, t)}>
              <i style={{ background: colors[t] }} />
              <span>{label(r, t)}</span>
            </div>
          ))}
          <div className="memlabel">
            <b>RAM</b>
            <small>{cur[5] * 4} KiB</small>
          </div>
        </div>
        <div
          className="tracks"
          onClick={go}
          role="img"
          aria-label="Task activity and page use over logical time. Use the playback slider to inspect events."
        >
          <div className="ruler">
            {bars.map((i) => (
              <span key={i} style={{ left: ((i + 0.5) / end) * 100 + "%" }}>
                {pad(i)}
              </span>
            ))}
          </div>
          {bars.map((i) => (
            <i
              className="gridline"
              key={i}
              style={{ left: ((i + 0.5) / end) * 100 + "%" }}
            />
          ))}
          {tasks.map((t) => (
            <div className="lane" key={t}>
              {es
                .filter((e) => e[2] === t)
                .map((e) => {
                  const waiting = e[3] === 7,
                    after = waiting
                      ? es.find((x) => x[2] === t && x[0] > e[0])
                      : null;
                  const width = waiting ? (after ? after[1] : end) - e[1] : 1;
                  return (
                    <span
                      key={e[0]}
                      title={"Tick " + e[1] + " · " + describe(r, e)}
                      className={
                        "bar " +
                        (waiting ? "waiting" : e[3] === 8 ? "exit" : "")
                      }
                      style={{
                        backgroundColor: waiting ? "" : colors[t],
                        left: (e[1] * 100) / end + "%",
                        width: (100 * width) / end + "%",
                      }}
                    />
                  );
                })}
            </div>
          ))}
          <svg
            viewBox={"0 0 " + end + " 56"}
            preserveAspectRatio="none"
            className="mem"
            aria-hidden="true"
          >
            <defs>
              <linearGradient id="water" x2="0" y2="1">
                <stop stopColor="#95ebc2" stopOpacity=".42" />
                <stop offset="1" stopColor="#95ebc2" stopOpacity=".03" />
              </linearGradient>
            </defs>
            <path d={path + "V56 H0 Z"} fill="url(#water)" />
            <path
              d={path}
              vectorEffect="non-scaling-stroke"
              stroke="#9fefc7"
              strokeWidth="2"
              fill="none"
            />
          </svg>
          <span
            className="cursor"
            style={{ left: ((cur[1] + 0.5) * 100) / end + "%" }}
          />
        </div>
      </div>
      <div className="legend">
        <span>
          <i />
          Scheduled
        </span>
        <span>
          <i className="waiting" />
          Lock wait
        </span>
        <span>
          <i />
          Page use
        </span>
      </div>
      <div className="transport">
        <button
          className="play"
          aria-label={playing ? "Pause" : pos === last ? "Replay" : "Play"}
          onClick={() => {
            if (pos === last) seek(0);
            setPlaying(!playing);
          }}
        >
          {playing ? <Pause /> : <Play />}
        </button>
        <button
          className="plain"
          aria-label="Previous event"
          disabled={!pos}
          onClick={() => seek(pos - 1)}
        >
          <StepBack />
        </button>
        <button
          className="plain"
          aria-label="Next event"
          disabled={pos === last}
          onClick={() => seek(pos + 1)}
        >
          <StepForward />
        </button>
        <input
          type="range"
          aria-label="Playback position"
          min="0"
          max={last}
          value={pos}
          onChange={(e) => seek(+e.target.value)}
          style={{ "--at": (100 * pos) / (last || 1) + "%" }}
        />
        <button
          className="speed"
          aria-label="Playback speed"
          onClick={() => setRate(rate === 4 ? 0.5 : rate * 2)}
        >
          {rate}×
        </button>
      </div>
      <div className="readout">
        <span className="mono">#{pad(pos)}</span>
        <strong style={{ color: colors[cur[2]] }}>{label(r, cur[2])}</strong>
        <span>{describe(r, cur)}</span>
      </div>
    </section>
  );
}
function Diagnosis({ r, edit, seek }) {
  const [title, body, fix] = finding(r),
    score = distance(r),
    unusual = score > model.threshold;
  const ok = r.state === "complete";
  return (
    <section className="card diagnosis">
      <div className="heading">
        <h2>
          <ScanLine />
          Trace findings
        </h2>
        <span className="mono">FULL RUN</span>
      </div>
      <div className="insight">
        <div className={"flag " + (ok ? "ok" : "")}>
          {ok ? <Check /> : <TriangleAlert />}
          {title}
        </div>
        {r.cycle.length > 0 && (
          <div className="cycle">
            {r.cycle.map((id, i) => (
              <React.Fragment key={i}>
                {i > 0 && <ArrowRight />}
                <button
                  title="Inspect wait event"
                  style={{ color: colors[id] }}
                  onClick={() => {
                    const e = r.events
                      .filter((x) => x[2] === id && x[3] === 7)
                      .pop();
                    if (e) seek(e[0]);
                  }}
                >
                  {label(r, id)}
                </button>
              </React.Fragment>
            ))}
          </div>
        )}
        <p>{body}</p>
        <p className="fix">
          <b>Try this</b> {fix}
        </p>
        {edit && (
          <button className="action" onClick={edit}>
            Edit in MiniLang <ArrowUpRight />
          </button>
        )}
      </div>
      <details className="model">
        <summary>
          <Cpu />
          Baseline <strong>{unusual ? "Unusual" : "In range"}</strong>
          <ChevronDown />
        </summary>
        <p>
          Nearest training run is {score.toFixed(2)} units away. The warning
          threshold is {model.threshold.toFixed(2)}. This model uses peak pages,
          waits and the longest idle interval.
        </p>
        <p>
          Trained on {model.samples.length} healthy QEMU runs. It flagged{" "}
          {model.heldout.flagged} of {model.heldout.normal} healthy holdouts.
          Treat it as a hint.
        </p>
      </details>
    </section>
  );
}
function Ledger({ r, pos, seek, engine }) {
  const [task, setTask] = useState("all"),
    [kind, setKind] = useState("all");
  const rows = r.events.filter(
    (e) =>
      (task === "all" || +task === e[2]) && (kind === "all" || +kind === e[3]),
  );
  const list = useRef();
  useEffect(() => {
    const parent = list.current;
    const row = parent?.querySelector(".selected");
    if (
      row &&
      (row.offsetTop < parent.scrollTop ||
        row.offsetTop + row.offsetHeight >
          parent.scrollTop + parent.clientHeight)
    )
      parent.scrollTop = row.offsetTop - parent.clientHeight * 0.45;
  }, [pos, task, kind]);
  return (
    <section className="card ledger">
      <div className="heading">
        <h2>
          <Layers3 />
          Event log <small>{rows.length}</small>
        </h2>
        <div className="actions">
          <button
            className="plain"
            onClick={() => save("pulse.log", serial(r))}
          >
            <Download />
            Log
          </button>
          <button
            className="plain"
            onClick={() => save("pulse.vdb", engine(2, serial(r)))}
          >
            <DatabaseZap />
            VaultDB
          </button>
        </div>
      </div>
      <div className="filters">
        <select
          aria-label="Filter by task"
          value={task}
          onChange={(e) => setTask(e.target.value)}
        >
          <option value="all">All tasks</option>
          {Array.from({ length: r.events[0][4] + 1 }, (_, i) => (
            <option key={i} value={i}>
              {label(r, i)}
            </option>
          ))}
        </select>
        <select
          aria-label="Filter by event"
          value={kind}
          onChange={(e) => setKind(e.target.value)}
        >
          <option value="all">All events</option>
          {[...new Set(r.events.map((e) => e[3]))]
            .sort((a, b) => a - b)
            .map((k) => (
              <option key={k} value={k}>
                {operations[k]}
              </option>
            ))}
        </select>
      </div>
      <div className="record fields">
        <span>TICK</span>
        <span>TASK</span>
        <span>EVENT</span>
        <span>DETAIL</span>
        <span>RAM</span>
      </div>
      <div className="rows" ref={list}>
        {rows.map((e) => (
          <button
            key={e[0]}
            className={"record " + (pos === e[0] ? "selected" : "")}
            onClick={() => seek(e[0])}
          >
            <span className="mono">{pad(e[1])}</span>
            <span style={{ color: colors[e[2]] }}>{label(r, e[2])}</span>
            <span>{operations[e[3]]}</span>
            <span>{describe(r, e)}</span>
            <span className="mono">{e[5] * 4} KiB</span>
          </button>
        ))}
        {!rows.length && <p className="empty">No events match both filters.</p>}
      </div>
    </section>
  );
}
const help = [
  [
    "task NAME { … }",
    "Start a task. Each ready task gets one instruction per turn.",
  ],
  ["run 3", "Spend three scheduled turns doing work."],
  [
    "alloc 2 · free 2",
    "Reserve or release two 4 KiB pages. Tasks can only release their own pages.",
  ],
  ["lock 1 · unlock 1", "Take or release a shared lock numbered 1 to 4."],
  ["sleep 5", "Skip the next five logical ticks."],
  ["repeat 3 { … }", "Expand a block three times. Nest up to four repeats."],
  ["panic 42", "Stop with a chosen code from 1 to 255."],
  ["# comment", "Ignore the rest of this line."],
];
function Editor({ source, change, run, problem, reset }) {
  const lines = source.split("\n").length;
  const gutter = useRef();
  return (
    <div className="columns editor">
      <section className="card">
        <div className="heading">
          <h2>
            <FileCode2 />
            workload.mini
          </h2>
          <button className="plain" onClick={reset}>
            <RotateCcw />
            Reset
          </button>
        </div>
        <div className="code">
          <pre ref={gutter} aria-hidden="true">
            {Array.from({ length: lines }, (_, i) => pad(i + 1)).join("\n")}
          </pre>
          <textarea
            aria-label="MiniLang source"
            autoCorrect="off"
            autoCapitalize="none"
            spellCheck={false}
            value={source}
            wrap="off"
            onScroll={(e) => (gutter.current.scrollTop = e.target.scrollTop)}
            onChange={(e) => change(e.target.value)}
            onKeyDown={(e) => {
              if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
                e.preventDefault();
                run();
              }
            }}
          />
        </div>
        {problem && (
          <div className="error" role="alert">
            {problem}
          </div>
        )}
        <div className="toolbar">
          <button
            className="plain"
            onClick={() => save("workload.mini", source)}
          >
            <Download />
            Save .mini
          </button>
          <button className="filled" onClick={run}>
            <Play />
            Run simulation
          </button>
        </div>
      </section>
      <aside className="card guide">
        <h2>
          <BookOpen />
          MiniLang reference
        </h2>
        <p>
          Try swapping Cache’s lock order in the deadlock example. Run it again
          and look for a clean exit.
        </p>
        {help.map(([cmd, note]) => (
          <div key={cmd}>
            <code>{cmd}</code>
            <p>{note}</p>
          </div>
        ))}
        <p>
          Limits per simulation include 4 tasks, 47 expanded instructions each,
          16 pages, 512 ticks and 8 KiB of source. The simulator uses the same
          Rust scheduler as the kernel.
        </p>
      </aside>
    </div>
  );
}
function Guide() {
  return (
    <section className="card handbook">
      <h2>
        <BookOpen />
        Your first investigation
      </h2>
      <ol>
        <li>
          <b>Find the circular wait.</b> Open Deadlock in Trace studio. Select
          Index and Cache in the cycle. At ticks 21 and 22, each task asks for
          the lock already held by the other.
        </li>
        <li>
          <b>Change the program.</b> Choose Edit in MiniLang. In Cache, acquire
          lock 1 before lock 2 and release lock 2 before lock 1. Run the
          simulation.
        </li>
        <li>
          <b>Check the evidence.</b> A temporary wait is normal. If all tasks
          finish, the cycle is gone. Use the playback controls to inspect each
          turn.
        </li>
        <li>
          <b>Save the run.</b> Download a plain serial log or a checksummed
          VaultDB file. Open either through Import. Saved traces retain numeric
          task IDs. Save the script separately for names.
        </li>
      </ol>
      <h2>
        <Cpu />
        What runs here
      </h2>
      <p>
        Six example logs come from a bare-metal Rust kernel in QEMU. The studio
        replays those captures and checks each against a local Rust WebAssembly
        simulator. New MiniLang runs in the browser use the simulator. You can
        boot the same source through the desktop command line.
      </p>
      <p>
        Ticks measure scheduler turns. RAM is the task page pool, excluding the
        kernel. PulseOS is an educational experiment with no hardware
        installation, process isolation or real-time guarantees. The anomaly
        baseline is experimental.
      </p>
      <p>
        Everything in this studio runs locally after loading. Export your edits
        before closing the page.
      </p>
    </section>
  );
}
function Studio({ engine }) {
  const [page, setPage] = useState("studio"),
    [scenario, setScenario] = useState("deadlock");
  const [r, setR] = useState(() => capture(engine, "deadlock"));
  const [pos, setPos] = useState(r.events.length - 1),
    [playing, setPlaying] = useState(false),
    [rate, setRate] = useState(1);
  const [source, setSource] = useState(cases.deadlock.source),
    [base, setBase] = useState(cases.deadlock.source);
  const [problem, setProblem] = useState(""),
    [error, setError] = useState("");
  const file = useRef();
  const last = r.events.length - 1;
  function seek(n) {
    setPlaying(false);
    setPos(n);
  }
  function show(name, report) {
    setScenario(name);
    setR(report);
    seek(report.events.length - 1);
    setPage("studio");
    setProblem("");
    setError("");
  }
  function sample(name) {
    setBase(cases[name].source);
    setSource(cases[name].source);
    if (page === "editor") {
      setScenario(name);
      setProblem("");
      setError("");
      const next = capture(engine, name);
      setR(next);
      seek(next.events.length - 1);
    } else show(name, capture(engine, name));
  }
  function run() {
    try {
      show("custom", engine(0, source));
      window.scrollTo?.(0, 0);
    } catch (e) {
      setProblem(e.message);
    }
  }
  async function open(e) {
    const f = e.target.files?.[0];
    e.target.value = "";
    if (!f) return;
    try {
      if (f.size > 65536) throw Error("Import files up to 64 KiB.");
      if (f.name.toLowerCase().endsWith(".mini")) {
        if (f.size > 8192) throw Error("MiniLang files must fit in 8 KiB.");
        const s = await f.text();
        setSource(s);
        setBase(s);
        setError("");
        setProblem("");
        setPlaying(false);
        setPage("editor");
      } else show("import", engine(1, new Uint8Array(await f.arrayBuffer())));
    } catch (err) {
      setError(err.message);
    }
  }
  useEffect(() => {
    if (!playing) return;
    if (pos >= last) {
      setPlaying(false);
      return;
    }
    const id = setTimeout(
      () => setPos((x) => Math.min(last, x + 1)),
      350 / rate,
    );
    return () => clearTimeout(id);
  }, [playing, pos, last, rate]);
  const here = page === "studio";
  return (
    <>
      <header>
        <div className="wrap top">
          <div className="brand">
            <span>
              <Activity />
            </span>
            PulseOS <small>V12</small>
          </div>
          <nav>
            {[
              ["studio", "Trace studio", PanelTop],
              ["editor", "MiniLang", Terminal],
              ["guide", "Guide", BookOpen],
            ].map(([p, n, Icon]) => (
              <button
                className={page === p ? "active" : ""}
                key={p}
                onClick={() => {
                  setPage(p);
                  setPlaying(false);
                }}
              >
                <Icon />
                {n}
              </button>
            ))}
          </nav>
          <input
            ref={file}
            hidden
            type="file"
            accept=".mini,.vdb,.log,text/plain,application/octet-stream"
            onChange={open}
            aria-label="Load file"
          />
          <button
            className="import"
            title="Open a .log, .vdb or .mini file"
            onClick={() => file.current.click()}
          >
            <Upload />
            Import
          </button>
        </div>
      </header>
      <main className="wrap">
        {error && (
          <div role="alert" className="error">
            {error} <button onClick={() => setError("")}>Dismiss</button>
          </div>
        )}
        <div className="intro">
          <div>
            <div className="eyebrow">
              <i />
              {here
                ? scenario === "custom"
                  ? "WASM SIMULATION"
                  : scenario === "import"
                    ? "IMPORTED TRACE"
                    : "QEMU CAPTURE"
                : page === "editor"
                  ? "RUST / WEBASSEMBLY"
                  : "PULSEOS / V12"}
            </div>
            <h1>
              {here
                ? "Trace studio"
                : page === "editor"
                  ? "MiniLang"
                  : "Lab guide"}
            </h1>
          </div>
          {here && (
            <div className="stats">
              {[
                ["Ticks", r.events[last][1]],
                ["Tasks", r.events[0][4]],
                ["Peak RAM", r.peak * 4 + " KiB"],
                ["Waits", r.waits],
              ].map(([title, value]) => (
                <div key={title}>
                  <span>{title}</span>
                  <b>{value}</b>
                </div>
              ))}
            </div>
          )}
        </div>
        {page !== "guide" && (
          <div className="cases" aria-label="Example workloads">
            {scenarios.map(([id, name, Icon]) => (
              <button
                key={id}
                aria-pressed={scenario === id}
                onClick={() => sample(id)}
              >
                <Icon />
                {name}
              </button>
            ))}
          </div>
        )}
        {here ? (
          <>
            <div className="columns">
              <Timeline
                {...{ r, pos, seek, playing, setPlaying, rate, setRate }}
              />
              <Diagnosis
                r={r}
                seek={seek}
                edit={
                  scenario === "import"
                    ? null
                    : () => {
                        setPlaying(false);
                        setPage("editor");
                        window.scrollTo?.(0, 0);
                      }
                }
              />
            </div>
            <Ledger
              key={scenario + serial(r)}
              r={r}
              pos={pos}
              seek={seek}
              engine={engine}
            />
          </>
        ) : page === "editor" ? (
          <Editor
            source={source}
            change={(s) => {
              setSource(s);
              setProblem("");
            }}
            run={run}
            reset={() => {
              setSource(base);
              setProblem("");
            }}
            problem={problem}
          />
        ) : (
          <Guide />
        )}
        <footer>
          <span>
            <Activity />
            PulseOS · Systems lab
          </span>
          <span>Rust kernel · VaultDB · Blood</span>
        </footer>
      </main>
    </>
  );
}
const root = createRoot(document.getElementById("root"));
loadEngine(Uint8Array.from(atob(__WASM__), (c) => c.charCodeAt(0)))
  .then((engine) => root.render(<Studio engine={engine} />))
  .catch(() =>
    root.render(
      <main className="wrap">
        This studio needs a browser with WebAssembly enabled. Try a current
        browser.
      </main>,
    ),
  );
