#!/usr/bin/env python3
"""Unit tests for scripts/generate-altstore-source.py."""

from __future__ import annotations

import hashlib
import importlib.util
import json
import plistlib
import tempfile
import unittest
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TEMPLATE_PATH = ROOT / "ios" / "altstore" / "source-template.json"


def _load_generator():
    script_path = ROOT / "scripts" / "generate-altstore-source.py"
    spec = importlib.util.spec_from_file_location("generate_altstore_source", script_path)
    assert spec and spec.loader
    module = importlib.util.module_from_spec(spec)
    import sys

    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


gen = _load_generator()


def _make_fake_ipa(
    dest: Path,
    *,
    bundle_id: str = "dev.seedseeker.ios",
    version: str = "0.23.0",
    build_version: str = "45",
    min_os: str = "26.0",
    extra_plist: dict | None = None,
    ext_plist: dict | None = None,
) -> Path:
    plist: dict = {
        "CFBundleIdentifier": bundle_id,
        "CFBundleShortVersionString": version,
        "CFBundleVersion": build_version,
        "MinimumOSVersion": min_os,
        "NSCameraUsageDescription": "Scan a Seed Seeker QR code to join a shared search.",
        "NSLocalNetworkUsageDescription": "Connect to your Seed Seeker cluster.",
    }
    if extra_plist:
        plist.update(extra_plist)
    with zipfile.ZipFile(dest, "w") as archive:
        archive.writestr("Payload/Seed Seeker.app/Info.plist", plistlib.dumps(plist))
        if ext_plist is not None:
            archive.writestr(
                "Payload/Seed Seeker.app/PlugIns/SeedSeekerShare.appex/Info.plist",
                plistlib.dumps(ext_plist),
            )
    return dest


class GenerateAltStoreSourceTests(unittest.TestCase):
    def setUp(self) -> None:
        self.template = json.loads(TEMPLATE_PATH.read_text(encoding="utf-8"))

    def test_generates_valid_source_and_matches_ipa_bytes(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            ipa = _make_fake_ipa(Path(tmp) / "app.ipa")
            meta = gen.inspect_ipa(ipa)
            source = gen.build_source(
                template=self.template,
                ipa_meta=meta,
                download_url="https://github.com/rat-punchers/shpd-seed-seeker/releases/download/v0.23.0/seed-seeker-v0.23.0-ios-arm64.ipa",
                release_date="2026-12-12T00:00:00Z",
                release_notes="Initial AltStore Classic release.",
                expected_tag="v0.23.0",
            )
            app = source["apps"][0]
            self.assertEqual(source["identifier"], "dev.seedseeker.altstore")
            self.assertEqual(app["developerName"], "Rat Punchers")
            self.assertEqual(len(app["versions"]), 1)
            latest = app["versions"][0]
            self.assertEqual(latest["version"], "0.23.0")
            self.assertEqual(latest["buildVersion"], "45")
            self.assertEqual(latest["minOSVersion"], "26.0")
            self.assertEqual(latest["size"], ipa.stat().st_size)
            self.assertEqual(latest["sha256"], hashlib.sha256(ipa.read_bytes()).hexdigest())
            self.assertNotIn("marketplaceID", source)
            self.assertNotIn("marketplaceID", app)

    def test_merges_existing_versions_newest_first(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            ipa_old = _make_fake_ipa(Path(tmp) / "old.ipa", version="0.22.0", build_version="44")
            first = gen.build_source(
                template=self.template,
                ipa_meta=gen.inspect_ipa(ipa_old),
                download_url="https://github.com/rat-punchers/shpd-seed-seeker/releases/download/v0.22.0/seed-seeker-v0.22.0-ios-arm64.ipa",
                release_date="2026-11-01T00:00:00Z",
                release_notes="Previous release.",
            )
            ipa_new = _make_fake_ipa(Path(tmp) / "new.ipa", version="0.23.0", build_version="45")
            merged = gen.build_source(
                template=self.template,
                ipa_meta=gen.inspect_ipa(ipa_new),
                download_url="https://github.com/rat-punchers/shpd-seed-seeker/releases/download/v0.23.0/seed-seeker-v0.23.0-ios-arm64.ipa",
                release_date="2026-12-12T00:00:00Z",
                release_notes="New release.",
                existing=first,
                expected_tag="v0.23.0",
            )
            versions = merged["apps"][0]["versions"]
            self.assertEqual([v["version"] for v in versions], ["0.23.0", "0.22.0"])
            self.assertEqual([v["buildVersion"] for v in versions], ["45", "44"])

    def test_idempotent_rerun_replaces_same_version_and_url(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            url = "https://github.com/rat-punchers/shpd-seed-seeker/releases/download/v0.23.0/seed-seeker-v0.23.0-ios-arm64.ipa"
            ipa = _make_fake_ipa(Path(tmp) / "app.ipa")
            first = gen.build_source(
                template=self.template,
                ipa_meta=gen.inspect_ipa(ipa),
                download_url=url,
                release_date="2026-12-12T00:00:00Z",
                release_notes="Old notes.",
            )
            rerun = gen.build_source(
                template=self.template,
                ipa_meta=gen.inspect_ipa(ipa),
                download_url=url,
                release_date="2026-12-12T01:00:00Z",
                release_notes="Updated notes.",
                existing=first,
            )
            versions = rerun["apps"][0]["versions"]
            self.assertEqual(len(versions), 1)
            self.assertEqual(versions[0]["localizedDescription"], "Updated notes.")

    def test_rejects_tag_mismatch(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            ipa = _make_fake_ipa(Path(tmp) / "app.ipa", version="0.23.0")
            with self.assertRaisesRegex(ValueError, "does not match IPA"):
                gen.build_source(
                    template=self.template,
                    ipa_meta=gen.inspect_ipa(ipa),
                    download_url="https://example.com/app.ipa",
                    release_date="2026-12-12T00:00:00Z",
                    release_notes="Mismatch.",
                    expected_tag="v0.24.0",
                )

    def test_rejects_undeclared_privacy_key_in_app_or_extension(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            ipa = _make_fake_ipa(
                Path(tmp) / "app.ipa",
                ext_plist={"NSPhotoLibraryUsageDescription": "Read screenshots."},
            )
            with self.assertRaisesRegex(ValueError, "appPermissions.privacy"):
                gen.build_source(
                    template=self.template,
                    ipa_meta=gen.inspect_ipa(ipa),
                    download_url="https://example.com/app.ipa",
                    release_date="2026-12-12T00:00:00Z",
                    release_notes="Privacy drift.",
                )

    def test_rejects_build_version_regression_for_same_version(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            ipa_higher = _make_fake_ipa(Path(tmp) / "v46.ipa", version="0.23.0", build_version="46")
            existing = gen.build_source(
                template=self.template,
                ipa_meta=gen.inspect_ipa(ipa_higher),
                download_url="https://example.com/v46.ipa",
                release_date="2026-12-12T00:00:00Z",
                release_notes="Build 46.",
            )
            ipa_lower = _make_fake_ipa(Path(tmp) / "v45.ipa", version="0.23.0", build_version="45")
            with self.assertRaisesRegex(ValueError, "regressed"):
                gen.build_source(
                    template=self.template,
                    ipa_meta=gen.inspect_ipa(ipa_lower),
                    download_url="https://example.com/v45.ipa",
                    release_date="2026-12-12T00:00:00Z",
                    release_notes="Build 45.",
                    existing=existing,
                )

    def test_cli_validate_only_and_output_file(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            ipa = _make_fake_ipa(Path(tmp) / "app.ipa")
            out = Path(tmp) / "altstore.json"
            notes_file = Path(tmp) / "notes.md"
            notes_file.write_text("Line 1\nLine 2\n", encoding="utf-8")

            rc = gen.main([
                "--template", str(TEMPLATE_PATH),
                "--ipa", str(ipa),
                "--download-url", "https://example.com/app.ipa",
                "--tag", "v0.23.0",
                "--validate-only",
            ])
            self.assertEqual(rc, 0)
            self.assertFalse(out.exists())

            rc = gen.main([
                "--template", str(TEMPLATE_PATH),
                "--ipa", str(ipa),
                "--download-url", "https://example.com/app.ipa",
                "--tag", "v0.23.0",
                "--notes-file", str(notes_file),
                "--output", str(out),
            ])
            self.assertEqual(rc, 0)
            written = json.loads(out.read_text(encoding="utf-8"))
            self.assertEqual(written["apps"][0]["versions"][0]["localizedDescription"], "Line 1\nLine 2")

    def test_rejects_missing_or_empty_identifier(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            ipa = _make_fake_ipa(Path(tmp) / "app.ipa")
            meta = gen.inspect_ipa(ipa)
            for bad_tpl in ({k: v for k, v in self.template.items() if k != "identifier"}, {**self.template, "identifier": "  "}):
                with self.assertRaisesRegex(ValueError, "identifier"):
                    gen.build_source(bad_tpl, meta, "https://example.com/app.ipa", "2026-12-12T00:00:00Z", "Notes.")

    def test_rejects_duplicate_version_with_different_download_url(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            ipa = _make_fake_ipa(Path(tmp) / "app.ipa")
            meta = gen.inspect_ipa(ipa)
            existing = gen.build_source(self.template, meta, "https://example.com/a.ipa", "2026-12-12T00:00:00Z", "First.")
            with self.assertRaisesRegex(ValueError, "different downloadURL"):
                gen.build_source(self.template, meta, "https://example.com/b.ipa", "2026-12-12T01:00:00Z", "Second.", existing=existing)

    def test_rejects_marketplace_id_at_source_app_and_version_levels(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            ipa = _make_fake_ipa(Path(tmp) / "app.ipa")
            meta = gen.inspect_ipa(ipa)
            valid = gen.build_source(self.template, meta, "https://example.com/app.ipa", "2026-12-12T00:00:00Z", "Notes.")

            root_bad = json.loads(json.dumps(valid))
            root_bad["marketplaceID"] = "123"
            with self.assertRaisesRegex(ValueError, "marketplaceID"):
                gen.validate_source(root_bad, meta)

            app_bad = json.loads(json.dumps(valid))
            app_bad["apps"][0]["marketplaceID"] = "123"
            with self.assertRaisesRegex(ValueError, "marketplaceID"):
                gen.validate_source(app_bad, meta)

            ver_bad = json.loads(json.dumps(valid))
            ver_bad["apps"][0]["versions"][0]["marketplaceID"] = "123"
            with self.assertRaisesRegex(ValueError, "marketplaceID"):
                gen.validate_source(ver_bad, meta)

    def test_validates_dict_screenshots_and_dimensions(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            ipa = _make_fake_ipa(Path(tmp) / "app.ipa")
            meta = gen.inspect_ipa(ipa)
            tpl = json.loads(json.dumps(self.template))
            tpl["apps"][0]["screenshots"] = {
                "iphone": ["https://example.com/iphone.png"],
                "ipad": [{"imageURL": "https://example.com/ipad.png", "width": 2048, "height": 2732}],
            }
            source = gen.build_source(tpl, meta, "https://example.com/app.ipa", "2026-12-12T00:00:00Z", "Notes.")
            self.assertEqual(source["apps"][0]["screenshots"]["ipad"][0]["width"], 2048)

            for bad_entry in (
                {"imageURL": "http://example.com/ipad.png", "width": 2048, "height": 2732},
                {"imageURL": "https://example.com/ipad.png", "width": 0},
                {"imageURL": "https://example.com/ipad.png", "height": True},
                123,
            ):
                bad_tpl = json.loads(json.dumps(self.template))
                bad_tpl["apps"][0]["screenshots"] = {"ipad": [bad_entry]}
                with self.assertRaises(ValueError):
                    gen.build_source(bad_tpl, meta, "https://example.com/app.ipa", "2026-12-12T00:00:00Z", "Notes.")


if __name__ == "__main__":
    unittest.main()
