#!/usr/bin/env python3
"""Generate and validate an AltStore Classic (and SideStore) source JSON."""

from __future__ import annotations

import argparse
import copy
import datetime as dt
import hashlib
import json
import os
import plistlib
import sys
import zipfile
from dataclasses import dataclass
from pathlib import Path
from typing import Any

ALLOWED_CATEGORIES = frozenset({
    "developer", "entertainment", "games", "lifestyle",
    "other", "photo-video", "social", "utilities",
})


@dataclass(frozen=True)
class IpaMetadata:
    bundle_id: str
    version: str
    build_version: str
    min_os_version: str
    size: int
    sha256: str
    privacy_keys: dict[str, str]


def _sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def _is_main_plist(name: str) -> bool:
    p = Path(name).parts
    return len(p) == 3 and p[0] == "Payload" and p[1].endswith(".app") and p[2] == "Info.plist"


def _is_ext_plist(name: str) -> bool:
    p = Path(name).parts
    return len(p) == 5 and p[0] == "Payload" and p[1].endswith(".app") and p[2] == "PlugIns" and p[3].endswith(".appex") and p[4] == "Info.plist"


def _usage_descriptions(plist: dict[str, Any]) -> dict[str, str]:
    return {k: str(v) for k, v in plist.items() if k.startswith("NS") and k.endswith("UsageDescription")}


def inspect_ipa(ipa_path: Path) -> IpaMetadata:
    if not ipa_path.is_file():
        raise ValueError(f"IPA not found: {ipa_path}")

    with zipfile.ZipFile(ipa_path, "r") as archive:
        names = archive.namelist()
        main_plists = [n for n in names if _is_main_plist(n)]
        if len(main_plists) != 1:
            raise ValueError(f"Expected 1 Payload/*.app/Info.plist, found {len(main_plists)}")
        main_plist = plistlib.loads(archive.read(main_plists[0]))
        privacy_keys = _usage_descriptions(main_plist)
        for ext_name in (n for n in names if _is_ext_plist(n)):
            for k, v in _usage_descriptions(plistlib.loads(archive.read(ext_name))).items():
                privacy_keys.setdefault(k, v)

    def req(key: str) -> str:
        val = main_plist.get(key)
        if not isinstance(val, str) or not val.strip():
            raise ValueError(f"Main Info.plist missing non-empty string key: {key}")
        return val.strip()

    return IpaMetadata(
        bundle_id=req("CFBundleIdentifier"),
        version=req("CFBundleShortVersionString"),
        build_version=req("CFBundleVersion"),
        min_os_version=req("MinimumOSVersion"),
        size=os.path.getsize(ipa_path),
        sha256=_sha256_file(ipa_path),
        privacy_keys=privacy_keys,
    )


def _require_https(url: Any, field: str) -> None:
    if not isinstance(url, str) or not url.startswith("https://"):
        raise ValueError(f"{field} must be an https:// URL, got: {url!r}")


def _require_non_empty_str(obj: dict[str, Any], key: str, ctx: str) -> None:
    if not isinstance(obj.get(key), str) or not obj[key].strip():
        raise ValueError(f"{ctx} missing required string field: {key}")


def _validate_screenshot(item: Any, field: str) -> None:
    if isinstance(item, str):
        _require_https(item, field)
        return
    if not isinstance(item, dict):
        raise ValueError(f"{field} must be an https:// URL or screenshot object")
    _require_https(item.get("imageURL"), f"{field}.imageURL")
    for dim in ("width", "height"):
        val = item.get(dim)
        if val is not None and (isinstance(val, bool) or not isinstance(val, int) or val <= 0):
            raise ValueError(f"{field}.{dim} must be a positive integer")


def _validate_screenshots(screenshots: Any) -> None:
    if screenshots is None:
        return
    if isinstance(screenshots, list):
        groups = [("screenshots", screenshots)]
    elif isinstance(screenshots, dict):
        groups = [(f"screenshots.{device}", items) for device, items in screenshots.items()]
    else:
        raise ValueError("screenshots must be a list or device dictionary")
    for prefix, items in groups:
        if not isinstance(items, list):
            raise ValueError(f"{prefix} must be a list")
        for i, item in enumerate(items):
            _validate_screenshot(item, f"{prefix}[{i}]")


def _prior_versions(existing: dict[str, Any] | None, bundle_id: str) -> list[dict[str, Any]]:
    if not existing:
        return []
    for app in existing.get("apps", []):
        if isinstance(app, dict) and app.get("bundleIdentifier") == bundle_id:
            versions = app.get("versions", [])
            if isinstance(versions, list):
                return [copy.deepcopy(v) for v in versions if isinstance(v, dict)]
    return []


def _parse_int(value: Any) -> int | None:
    try:
        return int(str(value))
    except (TypeError, ValueError):
        return None


def build_source(
    template: dict[str, Any],
    ipa_meta: IpaMetadata,
    download_url: str,
    release_date: str,
    release_notes: str,
    existing: dict[str, Any] | None = None,
    expected_tag: str | None = None,
) -> dict[str, Any]:
    if expected_tag is not None and expected_tag.removeprefix("v") != ipa_meta.version:
        raise ValueError(
            f"Tag {expected_tag!r} does not match IPA CFBundleShortVersionString {ipa_meta.version!r}"
        )

    source = copy.deepcopy(template)
    apps = source.get("apps")
    if not isinstance(apps, list) or not apps:
        raise ValueError("Template must define a non-empty apps list")

    matches = [a for a in apps if isinstance(a, dict) and a.get("bundleIdentifier") == ipa_meta.bundle_id]
    if len(matches) != 1:
        raise ValueError(f"Template must contain 1 app for {ipa_meta.bundle_id!r}")
    app = matches[0]

    new_version: dict[str, Any] = {
        "version": ipa_meta.version,
        "buildVersion": ipa_meta.build_version,
        "date": release_date,
        "localizedDescription": release_notes.strip(),
        "downloadURL": download_url,
        "size": ipa_meta.size,
        "sha256": ipa_meta.sha256,
        "minOSVersion": ipa_meta.min_os_version,
    }

    kept_prior: list[dict[str, Any]] = []
    new_build_int = _parse_int(ipa_meta.build_version)
    for prev in _prior_versions(existing, ipa_meta.bundle_id):
        prev_ver, prev_build = prev.get("version"), prev.get("buildVersion")
        if prev_ver == ipa_meta.version and prev_build == ipa_meta.build_version:
            if prev.get("downloadURL") and prev.get("downloadURL") != download_url:
                raise ValueError(f"Duplicate version {ipa_meta.version} ({ipa_meta.build_version}) points to a different downloadURL; bump CURRENT_PROJECT_VERSION")
            continue
        if prev_ver == ipa_meta.version and new_build_int is not None:
            prev_build_int = _parse_int(prev_build)
            if prev_build_int is not None and new_build_int < prev_build_int:
                raise ValueError(f"buildVersion {ipa_meta.build_version} regressed below {prev_build} for version {ipa_meta.version}")
        kept_prior.append(prev)

    app["versions"] = [new_version, *kept_prior]
    validate_source(source, ipa_meta)
    return source


def validate_source(source: dict[str, Any], ipa_meta: IpaMetadata) -> None:
    _require_non_empty_str(source, "name", "Source")
    _require_non_empty_str(source, "identifier", "Source")
    if "marketplaceID" in source:
        raise ValueError("PAL-only marketplaceID is not allowed in AltStore Classic sources")
    for field in ("iconURL", "headerURL", "website"):
        if source.get(field) is not None:
            _require_https(source[field], field)
    if not isinstance(source.get("news"), list):
        raise ValueError("Source news must be a list")
    apps = source.get("apps")
    if not isinstance(apps, list) or not apps:
        raise ValueError("Source apps must be a non-empty list")

    for app in apps:
        if "marketplaceID" in app:
            raise ValueError("PAL-only marketplaceID is not allowed on apps")
        for req in ("name", "bundleIdentifier", "developerName", "localizedDescription"):
            _require_non_empty_str(app, req, "App")
        _require_https(app.get("iconURL"), "app.iconURL")
        if app.get("category") is not None and app["category"] not in ALLOWED_CATEGORIES:
            raise ValueError(f"Invalid app category: {app['category']!r}")
        _validate_screenshots(app.get("screenshots"))

        perms = app.get("appPermissions")
        if not isinstance(perms, dict):
            raise ValueError("App must define appPermissions")
        entitlements, privacy = perms.get("entitlements"), perms.get("privacy")
        if not isinstance(entitlements, list) or not all(isinstance(e, str) for e in entitlements):
            raise ValueError("appPermissions.entitlements must be a list of strings")
        if not isinstance(privacy, dict) or not all(
            isinstance(k, str) and isinstance(v, str) for k, v in privacy.items()
        ):
            raise ValueError("appPermissions.privacy must be a dict of string descriptions")
        if app["bundleIdentifier"] == ipa_meta.bundle_id and set(privacy) != set(ipa_meta.privacy_keys):
            raise ValueError(
                "appPermissions.privacy keys do not match IPA Info.plist usage descriptions: "
                f"declared={sorted(privacy)}, ipa={sorted(ipa_meta.privacy_keys)}"
            )

        versions = app.get("versions")
        if not isinstance(versions, list) or not versions:
            raise ValueError("App must contain at least one version")
        for i, ver in enumerate(versions):
            if "marketplaceID" in ver:
                raise ValueError("PAL-only marketplaceID is not allowed on versions")
            for req in ("version", "buildVersion", "date", "minOSVersion"):
                _require_non_empty_str(ver, req, f"versions[{i}]")
            _require_https(ver.get("downloadURL"), f"versions[{i}].downloadURL")
            if not isinstance(ver.get("size"), int) or ver["size"] <= 0:
                raise ValueError(f"versions[{i}].size must be a positive integer")


def _parse_args(argv: list[str]) -> argparse.Namespace:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--template", type=Path, default=Path("ios/altstore/source-template.json"))
    p.add_argument("--ipa", type=Path, required=True)
    p.add_argument("--download-url", required=True)
    p.add_argument("--existing", type=Path)
    p.add_argument("--tag")
    p.add_argument("--date", default=dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"))
    p.add_argument("--notes", default="")
    p.add_argument("--notes-file", type=Path)
    p.add_argument("--output", type=Path)
    p.add_argument("--validate-only", action="store_true")
    return p.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = _parse_args(sys.argv[1:] if argv is None else argv)
    template = json.loads(args.template.read_text(encoding="utf-8"))
    existing = json.loads(args.existing.read_text(encoding="utf-8")) if args.existing else None
    notes = args.notes_file.read_text(encoding="utf-8") if args.notes_file else args.notes
    if not notes.strip():
        notes = f"Seed Seeker {args.tag}" if args.tag else "Seed Seeker iOS release"

    source = build_source(
        template, inspect_ipa(args.ipa), args.download_url, args.date, notes, existing, args.tag
    )
    rendered = json.dumps(source, indent=2, ensure_ascii=False) + "\n"
    if not args.validate_only:
        if args.output:
            args.output.parent.mkdir(parents=True, exist_ok=True)
            args.output.write_text(rendered, encoding="utf-8")
        else:
            sys.stdout.write(rendered)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
