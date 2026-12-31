import { readFileSync } from "node:fs";
import test from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";
import {
  loadEngine,
  cases,
  capture,
  serial,
  distance,
  model,
  finding,
} from "./engine.mjs";
const engine = await loadEngine(readFileSync("out/pulse.wasm"));
for (const key of Object.keys(cases)) {
  test(key + " serial capture equals Wasm and survives VaultDB export", () => {
    const r = capture(engine, key);
    assert.equal(serial(r), cases[key].log);
    const raw = engine(2, serial(r));
    assert.equal(serial(engine(1, raw)), serial(r));
    assert.ok(finding(r)[0]);
    if (key === "deadlock") assert.deepEqual(r.cycle, [1, 2, 1]);
    if (key === "stall") assert.ok(distance(r) > model.threshold);
  });
}
test("binary corruption, hostile text and oversized programs rejected", () => {
  const db = engine(2, cases.healthy.log);
  db[20] ^= 4;
  assert.throws(() => engine(1, db), /CRC32/);
  assert.throws(() => engine(1, "<script>"), /P12/);
  assert.throws(() => engine(0, "task <script>{run 3}"), /task name/);
  assert.throws(() => engine(0, "A".repeat(70000)), /64 KiB/);
  assert.throws(() => engine(0, "task A { repeat 47 { run 2 }}"), /47/);
  assert.throws(() => engine(0, "task A {\nlock 0\n}"), /Line 2/);
});
test("fixing the provided lock order removes the cycle", () => {
  const code = cases.deadlock.source.replace(
    "lock 2\n  run 2\n  lock 1\n  unlock 1\n  unlock 2",
    "lock 1\n  run 2\n  lock 2\n  unlock 2\n  unlock 1",
  );
  const fixed = engine(0, code);
  assert.equal(fixed.state, "complete");
  assert.equal(fixed.waits, 1);
});
test("bundled dashboard runs offline, filters waits and edits a program", async () => {
  const doc = readFileSync("dist/index.html", "utf8");
  assert.doesNotMatch(doc, /<(?:script|link) [^>]*(?:src|href)=["']https?:/i);
  const dom = new JSDOM(doc, {
    runScripts: "dangerously",
    pretendToBeVisual: true,
    url: "https://pulseos.invalid/",
    beforeParse(w) {
      Object.assign(w, {
        TextDecoder,
        TextEncoder,
        WebAssembly,
        scrollTo: () => {},
      });
    },
  });
  const d = dom.window.document;
  const wait = async (f) => {
    for (let i = 0; i < 100 && !f(); i++)
      await new Promise((r) => setTimeout(r, 18));
    assert.ok(f(), String(f));
  };
  const btn = (name) =>
    Array.from(d.querySelectorAll("button")).find(
      (e) => e.textContent.trim() === name,
    );
  try {
    await wait(() => btn("Edit in MiniLang"));
    assert.match(d.body.textContent, /Deadlock detected/);
    const select = d.querySelector('[aria-label="Filter by event"]');
    select.value = "7";
    select.dispatchEvent(new dom.window.Event("change", { bubbles: true }));
    await wait(() => d.querySelectorAll(".rows button").length === 2);
    d.querySelector(".rows button").click();
    await wait(() =>
      d.querySelector(".readout").textContent.includes("Waiting for lock 2"),
    );
    btn("Edit in MiniLang").click();
    await wait(() => btn("Run simulation"));
    const editor = d.querySelector("textarea");
    const update = (v) => {
      Object.getOwnPropertyDescriptor(
        dom.window.HTMLTextAreaElement.prototype,
        "value",
      ).set.call(editor, v);
      editor.dispatchEvent(new dom.window.Event("input", { bubbles: true }));
    };
    update("task Example {lock 0}");
    btn("Run simulation").click();
    await wait(() => d.querySelector("[role=alert]"));
    update("task Fixed { run 3 }");
    btn("Run simulation").click();
    await wait(() => d.body.textContent.includes("Clean exit"));
    assert.match(d.body.textContent, /WASM SIMULATION/);
    btn("Panic").click();
    await wait(() => d.body.textContent.includes("panic 42"));
    btn("Guide").click();
    await wait(() => d.body.textContent.includes("Your first investigation"));
  } finally {
    dom.window.close();
  }
});
