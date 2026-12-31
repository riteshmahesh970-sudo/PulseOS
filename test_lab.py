import json
import subprocess as sp
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import diagnose
import lab


class CaptureTests(unittest.TestCase):
    def setUp(self):
        self.fixture = json.loads((lab.ROOT / "captures.json").read_text())
        self.healthy = self.fixture["cases"]["healthy"]["log"].encode()

    def pulse(self, *args, stdin=None, ok=True):
        proc = sp.run([lab.PULSE, *args], input=stdin, capture_output=True, timeout=8)
        self.assertEqual(proc.returncode == 0, ok, proc.stderr)
        return proc.stdout

    def test_all_cases_round_trip(self):
        with tempfile.TemporaryDirectory() as folder:
            for name, case in self.fixture["cases"].items():
                with self.subTest(name=name):
                    db = Path(folder) / (name + ".vdb")
                    log = case["log"].encode()
                    report = json.loads(self.pulse("record", db, stdin=log))
                    self.assertEqual(self.pulse("query", db), log)
                    self.assertEqual(report, json.loads(self.pulse("report", db)))
                    self.assertEqual(report["state"], lab.CASES[name])
                    facts = diagnose.evidence(report, self.fixture["model"])
                    self.assertTrue(diagnose.explain(facts))
                    if name == "stall":
                        self.assertTrue(facts["unusual"])

    def test_never_overwrites(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "keep"
            path.write_bytes(b"keep")
            self.pulse("record", path, stdin=self.healthy, ok=False)
            self.pulse("compile", "panic.mini", path, ok=False)
            self.assertEqual(path.read_bytes(), b"keep")

    def test_interrupted_recording(self):
        with tempfile.TemporaryDirectory() as folder:
            db = Path(folder) / "record.vdb"
            raw = Path(folder) / "raw.log"
            self.pulse("record", db, raw, stdin=self.healthy[:-5], ok=False)
            self.assertEqual(raw.read_bytes(), self.healthy[:-5])
            self.assertEqual(json.loads(self.pulse("report", db))["state"], "incomplete")
            self.assertEqual(self.pulse("query", db), self.healthy.rsplit(b"\n", 2)[0] + b"\n")

    def test_recovery_does_not_hide_corruption(self):
        with tempfile.TemporaryDirectory() as folder:
            path, copy = Path(folder) / "a", Path(folder) / "b"
            self.pulse("record", path, stdin=self.healthy)
            raw = path.read_bytes()
            path.write_bytes(raw[:-3])
            self.pulse("report", path, ok=False)
            self.pulse("salvage", path, copy)
            self.assertEqual(copy.read_bytes(), raw[:-12])
            self.assertEqual(path.read_bytes(), raw[:-3])
            damaged = bytearray(raw)
            damaged[11] ^= 1
            path.write_bytes(damaged)
            self.pulse("salvage", path, Path(folder) / "c", ok=False)
            self.assertFalse((Path(folder) / "c").exists())

    def test_blood_refuses_bad_streams(self):
        for data in (b"bad\n", self.healthy[:-20], self.healthy.replace(b"P12 1 ", b"P12 3 ", 1),
                     self.healthy + self.healthy):
            result = sp.run(["blood", "run", "pulsecheck.blood"], input=data,
                            capture_output=True, timeout=30)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(b"Malformed", result.stderr + result.stdout)

    def test_heldout_programs_are_distinct(self):
        self.assertEqual(len({lab.training_program(i) for i in range(32)}), 32)
        self.assertEqual(len(self.fixture["model"]["samples"]), 24)

    @patch("diagnose.http.client.HTTPConnection")
    def test_model_optional_and_loopback_only(self, connection):
        facts = {"task": 2, "state": "fault"}
        instance = connection.return_value
        response = instance.getresponse.return_value
        response.status = 200
        response.read.return_value = b'{"response":"Check ownership"}'
        self.assertEqual(diagnose.ask_ollama(facts, "demo"), "Check ownership")
        connection.assert_called_once_with("127.0.0.1", 11434, timeout=30)
        self.assertEqual(instance.request.call_args.args[1], "/api/generate")
        self.assertNotIn("P12 ", instance.request.call_args.args[2])
        instance.close.assert_called_once()
        response.status = 404
        with self.assertRaises(ValueError):
            diagnose.ask_ollama(facts, "missing")

    def test_ollama_disabled_by_default(self):
        with patch("diagnose.http.client.HTTPConnection") as client, patch("builtins.print"):
            lab.diagnose(lab.OUT / "deadlock.vdb")
            client.assert_not_called()

    def test_no_unbootable_image(self):
        with tempfile.TemporaryDirectory() as folder:
            dest = Path(folder) / "trial.img"
            with self.assertRaises(ValueError):
                lab.image(b"short", dest)
            self.assertFalse(dest.exists())
