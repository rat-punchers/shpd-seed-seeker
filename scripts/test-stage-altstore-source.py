#!/usr/bin/env python3
"""Unit tests for scripts/stage-altstore-source.sh."""

from __future__ import annotations

import http.server
import json
import os
import subprocess
import tempfile
import threading
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / "scripts" / "stage-altstore-source.sh"

VALID_SOURCE = json.dumps({
    "name": "Seed Seeker",
    "identifier": "dev.seedseeker.altstore",
    "apps": [{
        "bundleIdentifier": "dev.seedseeker.ios",
        "versions": [{"version": "0.23.0", "buildVersion": "45"}],
    }],
})

EMPTY_VERSIONS_SOURCE = json.dumps({
    "name": "Seed Seeker",
    "identifier": "dev.seedseeker.altstore",
    "apps": [{"bundleIdentifier": "dev.seedseeker.ios", "versions": []}],
})


class _StubServer:
    def __init__(self, routes: dict[str, tuple[int, str, str]]) -> None:
        self.routes = routes
        self.requests: list[str] = []
        outer = self

        class Handler(http.server.BaseHTTPRequestHandler):
            def do_GET(self) -> None:
                outer.requests.append(self.path)
                status, content_type, body = outer.routes.get(
                    self.path, (404, "text/plain", "not found")
                )
                payload = body.encode("utf-8")
                self.send_response(status)
                self.send_header("Content-Type", content_type)
                self.send_header("Content-Length", str(len(payload)))
                self.end_headers()
                self.wfile.write(payload)

            def log_message(self, format: str, *args: object) -> None:
                return

        self._server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self._thread = threading.Thread(target=self._server.serve_forever, daemon=True)
        self._thread.start()

    def url(self, path: str) -> str:
        host, port = self._server.server_address
        return f"http://{host}:{port}{path}"

    def close(self) -> None:
        self._server.shutdown()
        self._server.server_close()


class StageAltStoreSourceTests(unittest.TestCase):
    def _run(self, *args: str, env_overrides: dict[str, str] | None = None) -> subprocess.CompletedProcess[str]:
        env = os.environ.copy()
        env.pop("ALTSTORE_PRIMARY_URL", None)
        env.pop("ALTSTORE_FALLBACK_URL", None)
        env.pop("SKIP_ALTSTORE_FETCH", None)
        if env_overrides:
            env.update(env_overrides)
        return subprocess.run(
            ["bash", str(SCRIPT), *args],
            cwd=ROOT,
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )

    def test_keeps_valid_existing_file(self) -> None:
        server = _StubServer({"/primary": (200, "application/json", VALID_SOURCE)})
        self.addCleanup(server.close)
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / "altstore.json"
            target.write_text(VALID_SOURCE, encoding="utf-8")
            res = self._run(
                str(target),
                env_overrides={
                    "ALTSTORE_PRIMARY_URL": server.url("/primary"),
                    "ALTSTORE_FALLBACK_URL": server.url("/fallback"),
                },
            )
            self.assertEqual(res.returncode, 0, res.stderr)
            self.assertEqual(server.requests, [])
            self.assertEqual(target.read_text(encoding="utf-8"), VALID_SOURCE)

    def test_rejects_invalid_and_empty_versions_existing_file(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            for name, content in (
                ("empty-versions.json", EMPTY_VERSIONS_SOURCE),
                ("spa.json", "<!doctype html><html><body>SPA</body></html>"),
            ):
                target = Path(tmp) / name
                target.write_text(content, encoding="utf-8")
                res = self._run(str(target))
                self.assertNotEqual(res.returncode, 0)
                self.assertIn("not a valid AltStore source JSON", res.stderr)

    def test_falls_back_when_primary_returns_html_spa_or_empty_versions(self) -> None:
        server = _StubServer({
            "/spa": (200, "text/html", "<!doctype html><html><body>SPA</body></html>"),
            "/template": (200, "application/json", EMPTY_VERSIONS_SOURCE),
            "/valid": (200, "application/json", VALID_SOURCE),
        })
        self.addCleanup(server.close)
        with tempfile.TemporaryDirectory() as tmp:
            for primary_path in ("/spa", "/template"):
                target = Path(tmp) / f"from{primary_path.replace('/', '_')}.json"
                res = self._run(
                    str(target),
                    env_overrides={
                        "ALTSTORE_PRIMARY_URL": server.url(primary_path),
                        "ALTSTORE_FALLBACK_URL": server.url("/valid"),
                    },
                )
                self.assertEqual(res.returncode, 0, res.stderr)
                self.assertEqual(target.read_text(encoding="utf-8"), VALID_SOURCE)

    def test_allow_missing_and_default_failure(self) -> None:
        server = _StubServer({"/missing": (404, "text/plain", "nope")})
        self.addCleanup(server.close)
        env = {
            "ALTSTORE_PRIMARY_URL": server.url("/missing"),
            "ALTSTORE_FALLBACK_URL": server.url("/missing"),
        }
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / "altstore.json"
            fail = self._run(str(target), env_overrides=env)
            self.assertNotEqual(fail.returncode, 0)
            self.assertFalse(target.exists())

            ok = self._run("--allow-missing", str(target), env_overrides=env)
            self.assertEqual(ok.returncode, 0, ok.stderr)
            self.assertFalse(target.exists())

    def test_skip_altstore_fetch_env(self) -> None:
        server = _StubServer({"/primary": (200, "application/json", VALID_SOURCE)})
        self.addCleanup(server.close)
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / "altstore.json"
            res = self._run(
                str(target),
                env_overrides={
                    "SKIP_ALTSTORE_FETCH": "1",
                    "ALTSTORE_PRIMARY_URL": server.url("/primary"),
                    "ALTSTORE_FALLBACK_URL": server.url("/fallback"),
                },
            )
            self.assertEqual(res.returncode, 0, res.stderr)
            self.assertEqual(server.requests, [])
            self.assertFalse(target.exists())


if __name__ == "__main__":
    unittest.main()
