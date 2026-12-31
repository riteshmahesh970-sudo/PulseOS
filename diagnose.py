"""Unsupervised nearest-neighbour baseline and optional local-only diagnosis."""
import http.client
import json
import math

FEATURES = ["peak pages", "lock waits", "longest idle interval"]


def features(report):
    return [report["peak"], report["waits"],
            max((e[4] for e in report["events"] if e[3] == 12), default=0)]


def distance(a, b, scale):
    return math.sqrt(sum(((x - y) / s) ** 2 for x, y, s in zip(a, b, scale)))


def fit(reports):
    samples = [features(r) for r in reports]
    if len(samples) < 3:
        raise ValueError("at least three training runs required")
    scale = [max(1, max(col) - min(col)) for col in zip(*samples)]
    loo = [min(distance(a, b, scale) for j, b in enumerate(samples) if i != j)
           for i, a in enumerate(samples)]
    return {"features": FEATURES, "samples": samples, "scale": scale,
            "threshold": max(0.5, max(loo) * 1.25)}


def score(report, model):
    return min(distance(features(report), b, model["scale"]) for b in model["samples"])


def evidence(report, model):
    end = report["events"][-1]
    s = score(report, model)
    return dict(state=report["state"], cycle=report["cycle"], task=end[2],
                last_argument=end[4], tick=end[1], features=features(report),
                distance=round(s, 4), unusual=s > model["threshold"])


def explain(facts):
    state = facts["state"]
    k = facts["last_argument"]
    at = f"Tick {facts['tick']}, task {facts['task']}"
    advice = {
        "deadlock": "Lock cycle " + " → ".join(map(str, facts["cycle"])) +
                    ". Acquire shared locks in ascending order in every task.",
        "exhausted": f"{at} requested {k} pages. Free pages before the next allocation.",
        "panic": f"{at} deliberately raised panic {k}. Inspect that MiniLang instruction.",
        "fault": f"{at} failed an operation. Check page and lock ownership in the preceding events.",
        "timeout": "The 512 tick limit was reached. Shorten sleeps or split this workload.",
        "incomplete": "The terminal event is missing. Re-capture the guest before drawing conclusions.",
        "complete": "All tasks finished. Inspect idle intervals and page usage if performance is unexpected."
    }
    return advice[state] + (" The activity is outside the training baseline." if facts["unusual"] else "")


def ask_ollama(facts, model):
    # Numeric evidence and a closed-set state only. No source files or log text.
    connection = http.client.HTTPConnection("127.0.0.1", 11434, timeout=30)
    body = {"model": model, "stream": False, "options": {"num_predict": 180},
            "prompt": "Explain this bounded teaching OS trace in three sentences. "
                      "Separate facts from hypotheses. Features are peak pages out of 16, "
                      "lock waits, longest idle interval. Task 0 denotes the scheduler. "
                      "Suggest one MiniLang experiment. " + json.dumps(facts)}
    try:
        connection.request("POST", "/api/generate", json.dumps(body), {"Content-Type": "application/json"})
        response = connection.getresponse()
        if response.status != 200:
            raise ValueError(f"local model returned HTTP {response.status}")
        payload = json.loads(response.read(65536))
        text = payload.get("response") if isinstance(payload, dict) else None
        if not isinstance(text, str) or not text.strip():
            raise ValueError("no model response")
        return "".join(c for c in text if c.isprintable() or c == "\n")[:2000]
    finally:
        connection.close()
