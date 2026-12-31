import data from "./captures.json" with { type: "json" };
export const { cases, model } = data;
const decoder = new TextDecoder(),
  encoder = new TextEncoder();
export const bytes = (value) =>
  typeof value === "string" ? encoder.encode(value) : value;
export async function loadEngine(binary) {
  const {
    instance: { exports: wasm },
  } = await WebAssembly.instantiate(binary);
  return function run(mode, input) {
    const b = bytes(input);
    if (b.length > 65536) throw Error("The file exceeds 64 KiB.");
    const start = wasm.input();
    new Uint8Array(wasm.memory.buffer, start, b.length).set(b);
    const n = wasm.execute(mode, b.length);
    const ptr = wasm.output();
    const response = new Uint8Array(
      wasm.memory.buffer,
      ptr,
      Math.abs(n),
    ).slice();
    if (n < 0) throw Error(decoder.decode(response));
    if (mode === 2) return response;
    return JSON.parse(decoder.decode(response));
  };
}
export function serial(report) {
  return report.events.map((r) => "P12 " + r.join(" ") + "\n").join("");
}
export function capture(engine, key) {
  const c = cases[key];
  const report = engine(1, c.log);
  const sim = engine(0, c.source);
  if (serial(sim) !== c.log)
    throw Error("Playback differs from the captured run");
  return { ...report, names: sim.names };
}
export function distance(report) {
  const features = [
    report.peak,
    report.waits,
    Math.max(0, ...report.events.filter((e) => e[3] === 12).map((e) => e[4])),
  ];
  return Math.min(
    ...model.samples.map((sample) =>
      Math.hypot(...sample.map((v, i) => (v - features[i]) / model.scale[i])),
    ),
  );
}
export const operations = [
  "Boot",
  "Run",
  "Allocate",
  "Free",
  "Sleep",
  "Lock",
  "Unlock",
  "Wait",
  "Exit",
  "Out of memory",
  "Panic",
  "Stop",
  "Idle",
  "Fault",
];
export const label = (r, i) =>
  i === 0 ? "Kernel" : r.names[i - 1] || "Task " + i;
export function describe(r, [, , task, op, n]) {
  return [
    "Started " + n + (n === 1 ? " task" : " tasks"),
    "Executed one instruction",
    "Reserved " + n + " pages",
    "Released " + n + " pages",
    "Sleeping for " + n + " ticks",
    "Acquired lock " + n,
    "Released lock " + n,
    "Waiting for lock " + Math.floor(n / 10) + " held by " + label(r, n % 10),
    "Exited and released resources",
    "Could not reserve " + n + " pages",
    "Raised panic " + n,
    ["All tasks finished", "No runnable tasks", "Tick limit reached"][n],
    "No work for " + n + " ticks",
    "Invalid operation or page marker",
  ][op];
}
export function finding(r) {
  const e = r.events[r.events.length - 1],
    who = label(r, e[2]),
    n = e[4];
  const idle = Math.max(0, ...r.events.map((x) => (x[3] === 12 ? x[4] : 0)));
  const texts = {
    complete:
      idle >= 10
        ? [
            "Long idle interval",
            "All tasks finished, but the scheduler had no runnable tasks for " +
              idle +
              " ticks.",
            "Try shorter sleeps or overlap work across tasks.",
          ]
        : [
            "Clean exit",
            "All tasks finished and released their resources.",
            "Change one instruction and compare the next trace.",
          ],
    deadlock: [
      "Deadlock detected",
      r.cycle.length === 2
        ? who + " recorded a task waiting on its own lock."
        : "Each task in this cycle needs a lock held by the next task. No task in the cycle can proceed.",
      "Acquire shared locks in the same order in every task. Release them in reverse order.",
    ],
    exhausted: [
      "Memory exhausted",
      who +
        " requested " +
        n +
        " pages with only " +
        (16 - e[5]) +
        " available.",
      "Free pages inside the loop or reduce each allocation.",
    ],
    panic: [
      "Kernel panic",
      who + " deliberately raised panic " + n + " at tick " + e[1] + ".",
      "Remove the panic instruction to test the remaining work.",
    ],
    fault: [
      "Operation failed",
      who + " failed a kernel check at tick " + e[1] + ".",
      "Check page counts and lock ownership before releasing resources.",
    ],
    timeout: [
      "Tick budget reached",
      "The scheduler stopped after 512 ticks.",
      "Shorten sleeps or divide the program into smaller tasks.",
    ],
    incomplete: [
      "Incomplete trace",
      "There is no terminal event in this recording.",
      "Recover the last valid frames or record another run.",
    ],
  };
  return texts[r.state];
}
