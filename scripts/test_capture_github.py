"""Offline checks of the bounded capture helper; no GitHub calls or source execution."""
import base64
import contextlib
import hashlib
import io
import json
import pathlib
import runpy
import sys
import tempfile
import unittest
from unittest import mock

ROOT = pathlib.Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts/capture_github.py"
FIXTURE = ROOT / "fixtures/portfolio-v1.json"


class CaptureTests(unittest.TestCase):
    def test_capture_is_read_only_revision_pinned_and_preserves_originals(self):
        original = FIXTURE.read_bytes()
        fixture = json.loads(original)
        artifacts = {
            e["artifact"]: (ROOT / "fixtures" / e["artifact"]).read_bytes()
            for e in fixture["evidence"]
        }
        responses = {}
        for r in fixture["repositories"]:
            prefix = "repos/" + r["full_name"]
            responses[prefix] = {
                "id": int(r["id"]), "default_branch": "main",
                "private": r["private"], "pushed_at": r["pushed_at"],
            }
            responses[prefix + "/commits/main"] = {"sha": r["revision"]}
            for e in fixture["evidence"]:
                if e["repository_id"] == r["id"]:
                    responses[prefix + "/contents/" + e["path"] + "?ref=" + r["revision"]] = {
                        "content": base64.b64encode(artifacts[e["artifact"]]).decode()
                    }

        def api(command):
            self.assertEqual(command[:2], ["gh", "api"])
            self.assertEqual(len(command), 3)
            self.assertIn(command[2], responses)
            return json.dumps(responses[command[2]]).encode()

        with tempfile.TemporaryDirectory(prefix="portfolio-capture-") as temp:
            dest = pathlib.Path(temp) / "new-capture"
            with mock.patch.object(sys, "argv", [str(SCRIPT), str(dest)]), mock.patch(
                "subprocess.check_output", side_effect=api
            ) as calls, contextlib.redirect_stdout(io.StringIO()):
                runpy.run_path(str(SCRIPT), run_name="__main__")
            self.assertEqual(len(calls.call_args_list), 18)
            self.assertEqual({c.args[0][2] for c in calls.call_args_list}, set(responses))
            captured = json.loads((dest / "portfolio-v1.json").read_bytes())
            for field in ["projects", "repositories", "project_repositories", "observations", "relationships"]:
                self.assertEqual(captured[field], fixture[field], field)
            for got, expected in zip(captured["evidence"], fixture["evidence"]):
                self.assertTrue(got["retrieved_at"])
                got["retrieved_at"] = expected["retrieved_at"]
                self.assertEqual(got, expected)
                raw = (dest / got["artifact"]).read_bytes()
                self.assertEqual(raw, artifacts[got["artifact"]])
                self.assertEqual(hashlib.sha256(raw).hexdigest(), got["sha256"])
        self.assertEqual(FIXTURE.read_bytes(), original)
        for name, raw in artifacts.items():
            self.assertEqual((ROOT / "fixtures" / name).read_bytes(), raw)

    def test_existing_capture_is_never_overwritten(self):
        with tempfile.TemporaryDirectory(prefix="portfolio-capture-") as temp:
            marker = pathlib.Path(temp) / "keep"
            marker.write_text("preserve")
            with mock.patch.object(sys, "argv", [str(SCRIPT), temp]), mock.patch(
                "subprocess.check_output"
            ) as calls, self.assertRaises(FileExistsError):
                runpy.run_path(str(SCRIPT), run_name="__main__")
            calls.assert_not_called()
            self.assertEqual(marker.read_text(), "preserve")

    def test_usage_error_does_not_call_github(self):
        with mock.patch.object(sys, "argv", [str(SCRIPT)]), mock.patch(
            "subprocess.check_output"
        ) as calls, self.assertRaises(SystemExit):
            runpy.run_path(str(SCRIPT), run_name="__main__")
        calls.assert_not_called()


if __name__ == "__main__":
    unittest.main()
