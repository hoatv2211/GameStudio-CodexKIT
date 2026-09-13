from __future__ import annotations

import json
import unittest
from pathlib import Path

from scripts.generate_adapters import generate_adapter
from tests._meta.support import temporary_directory, write_registries, write_skill


APPROVED_PROVENANCE_PAIRS = frozenset(
    {
        ("app/src/App.tsx", "app/src/App.tsx"),
        ("app/src/components/Sidebar.tsx", "app/src/panels/Sidebar.tsx"),
        ("app/src/components/StatusBar.tsx", "app/src/components/StatusBar.tsx"),
        ("app/src/studio/store.ts", "app/src/store/types.ts"),
        ("app/src/studio/store.ts", "app/src/store/useStore.ts"),
        ("app/src/panels/AIDock.tsx", "app/src/panels/AIDock.tsx"),
        ("app/src/panels/ToolActivityCard.tsx", "app/src/components/ai/ToolCard.tsx"),
        ("app/src/panels/ToolActivityCard.tsx", "app/src/components/ai/lib/toolEvent.ts"),
        ("app/src/panels/AIDock.tsx", "app/src/core/interaction.ts"),
        ("app/src/panels/ProjectFileTree.tsx", "app/src/panels/ProjectFileTree.tsx"),
        ("app/src/panels/SkillPicker.tsx", "app/src/lib/gameSkill.ts"),
        (
            "app/src/panels/BackendPanel.tsx",
            "app/src/components/RemoteWorkspaceStatusBadge.tsx",
        ),
        (
            "app/src/panels/ScheduledTaskDialog.tsx",
            "app/src/panels/ScheduledTaskDialog.tsx",
        ),
        ("backend/src/schedules.rs", "app/src/store/types.ts"),
        ("app/src/i18n/", "app/src/lib/i18n.ts"),
    }
)


def _validate_provenance_mappings(
    entries: list[dict[str, str]], repository_root: Path
) -> None:
    resolved_root = repository_root.resolve()
    actual_pairs: set[tuple[str, str]] = set()

    for entry in entries:
        raw_path = entry["path"]
        local_path = Path(raw_path)
        if local_path.is_absolute():
            raise AssertionError(
                f"local provenance path must be relative: {raw_path!r}"
            )
        if ".." in local_path.parts:
            raise AssertionError(
                f"local provenance path must not contain traversal: {raw_path!r}"
            )

        resolved_path = (resolved_root / local_path).resolve(strict=False)
        try:
            resolved_path.relative_to(resolved_root)
        except ValueError:
            raise AssertionError(
                "local provenance path resolves outside repository root: "
                f"{raw_path!r}"
            ) from None

        pair = (raw_path, entry["upstreamPath"])
        if pair not in APPROVED_PROVENANCE_PAIRS:
            raise AssertionError(f"unapproved provenance mapping: {pair!r}")
        if not resolved_path.exists():
            raise AssertionError(f"local provenance path does not exist: {raw_path!r}")
        actual_pairs.add(pair)

    missing_pairs = APPROVED_PROVENANCE_PAIRS - actual_pairs
    if missing_pairs:
        raise AssertionError(
            f"missing approved provenance pairs: {sorted(missing_pairs)!r}"
        )


class AppDistributionBoundaryTests(unittest.TestCase):
    """Keep the desktop application outside the canonical skill exports."""

    @staticmethod
    def _materialize_approved_provenance_fixture(
        repository_root: Path,
    ) -> list[dict[str, str]]:
        entries = [
            {
                "path": path,
                "upstreamPath": upstream_path,
                "mode": "reference",
                "note": "Adversarial governance fixture.",
            }
            for path, upstream_path in sorted(APPROVED_PROVENANCE_PAIRS)
        ]
        for path in {entry["path"] for entry in entries}:
            local_path = repository_root / path
            if path.endswith("/"):
                local_path.mkdir(parents=True, exist_ok=True)
            else:
                local_path.parent.mkdir(parents=True, exist_ok=True)
                local_path.write_text("fixture\n", encoding="utf-8")
        return entries

    def test_provenance_rejects_a_mapping_outside_the_approved_pair_set(self) -> None:
        with temporary_directory() as temp:
            repository_root = Path(temp) / "repository"
            entries = self._materialize_approved_provenance_fixture(repository_root)
            unexpected_path = repository_root / "app" / "src" / "unapproved.tsx"
            unexpected_path.parent.mkdir(parents=True, exist_ok=True)
            unexpected_path.write_text("fixture\n", encoding="utf-8")
            entries.append(
                {
                    "path": "app/src/unapproved.tsx",
                    "upstreamPath": "app/src/unapproved.tsx",
                    "mode": "reference",
                    "note": "This pair is intentionally outside the approved boundary.",
                }
            )

            with self.assertRaisesRegex(AssertionError, "unapproved provenance mapping"):
                _validate_provenance_mappings(entries, repository_root)

    def test_provenance_rejects_an_existing_absolute_local_path(self) -> None:
        with temporary_directory() as temp:
            repository_root = Path(temp) / "repository"
            entries = self._materialize_approved_provenance_fixture(repository_root)
            external_path = Path(temp) / "external.tsx"
            external_path.write_text("fixture\n", encoding="utf-8")
            entries[0] = {**entries[0], "path": str(external_path)}

            with self.assertRaisesRegex(AssertionError, "must be relative"):
                _validate_provenance_mappings(entries, repository_root)

    def test_provenance_rejects_existing_parent_traversal_before_existence(self) -> None:
        with temporary_directory() as temp:
            repository_root = Path(temp) / "repository"
            entries = self._materialize_approved_provenance_fixture(repository_root)
            external_path = Path(temp) / "outside.tsx"
            external_path.write_text("fixture\n", encoding="utf-8")
            entries[0] = {**entries[0], "path": "../outside.tsx"}

            with self.assertRaisesRegex(AssertionError, "must not contain traversal"):
                _validate_provenance_mappings(entries, repository_root)

    def test_provenance_rejects_a_local_path_that_resolves_outside_root(self) -> None:
        with temporary_directory() as temp:
            repository_root = Path(temp) / "repository"
            entries = self._materialize_approved_provenance_fixture(repository_root)
            if repository_root.drive:
                outside_path = r"\codex-provenance-outside-fixture.tsx"
            else:
                local_path = repository_root / "app" / "src" / "App.tsx"
                external_path = Path(temp) / "outside.tsx"
                external_path.write_text("fixture\n", encoding="utf-8")
                local_path.unlink()
                local_path.symlink_to(external_path)
                outside_path = "app/src/App.tsx"
            entry_index = next(
                index
                for index, entry in enumerate(entries)
                if entry["path"] == "app/src/App.tsx"
            )
            entries[entry_index] = {**entries[entry_index], "path": outside_path}

            with self.assertRaisesRegex(AssertionError, "resolves outside repository root"):
                _validate_provenance_mappings(entries, repository_root)

    def test_upstream_provenance_covers_the_approved_reference_boundary(self) -> None:
        repository_root = Path(__file__).resolve().parents[2]
        provenance_path = repository_root / "app" / "UPSTREAM_PROVENANCE.json"
        provenance = json.loads(provenance_path.read_text(encoding="utf-8"))

        self.assertEqual(
            provenance["upstream"],
            {
                "repository": "https://github.com/wellingfeng/UltraGameStudio",
                "commit": "6ec4cf7d3775ba4663534238e431296b37b6c446",
                "version": "0.5.16",
                "license": "MIT",
            },
        )
        self.assertEqual(provenance["referenceBoundary"], "read-only")

        entries = provenance["files"]
        _validate_provenance_mappings(entries, repository_root)

        valid_modes = {"reference", "adapted", "copied"}
        for entry in entries:
            with self.subTest(path=entry["path"], upstream_path=entry["upstreamPath"]):
                self.assertIn(entry["mode"], valid_modes)
                self.assertTrue(entry["note"].strip())

        self.assertEqual(
            provenance["copiedSource"],
            any(entry["mode"] == "copied" for entry in entries),
        )

    def test_repository_has_no_app_backend_tree(self) -> None:
        repository_root = Path(__file__).resolve().parents[2]
        self.assertFalse(
            (repository_root / "app" / "backend").exists(),
            "repository-root app/backend must remain absent; backend belongs at backend/",
        )

    def test_desktop_ci_tracks_every_bundled_catalog_source(self) -> None:
        repository_root = Path(__file__).resolve().parents[2]
        workflow = (repository_root / ".github/workflows/ci.yml").read_text(
            encoding="utf-8"
        )
        for path_filter in ("'agents/**'", "'skills/**'", "'registry/**'"):
            with self.subTest(path_filter=path_filter):
                self.assertIn(path_filter, workflow)
        self.assertIn("npm.cmd run package", workflow)
        self.assertIn("package_smoke.ps1", workflow)

    def test_package_freshness_tracks_bundled_resources_and_build_inputs(self) -> None:
        repository_root = Path(__file__).resolve().parents[2]
        smoke = (
            repository_root / "app/src-tauri/tests/package_smoke.ps1"
        ).read_text(encoding="utf-8")
        for relative_path in (
            "agents",
            "skills",
            "registry/capabilities.yaml",
            "registry/agent-roles.yaml",
            "app/index.html",
            "app/vite.config.ts",
            "app/tsconfig.json",
            "app/tsconfig.node.json",
            "app/src-tauri/build.rs",
            "app/src-tauri/icons",
        ):
            with self.subTest(relative_path=relative_path):
                self.assertIn(f"'{relative_path}'", smoke)

    def test_standard_adapters_exclude_desktop_app_tree_and_marker(self) -> None:
        with temporary_directory() as temp:
            source_root = Path(temp) / "source"
            destination_root = Path(temp) / "output"
            write_skill(source_root, "demo")
            write_registries(source_root, ["demo"])
            app_marker = source_root / "app" / "desktop-app-marker.txt"
            app_marker.parent.mkdir(parents=True)
            app_marker.write_text("desktop application source\n", encoding="utf-8")
            app_backend_marker = source_root / "app" / "backend" / "app-backend-marker.txt"
            app_backend_marker.parent.mkdir(parents=True)
            app_backend_marker.write_text("desktop backend source under app\n", encoding="utf-8")
            backend_marker = source_root / "backend" / "backend-source-marker.txt"
            backend_marker.parent.mkdir(parents=True)
            backend_marker.write_text("desktop backend source\n", encoding="utf-8")
            research_marker = source_root / ".research" / "upstream-marker.txt"
            research_marker.parent.mkdir(parents=True)
            research_marker.write_text("read-only research source\n", encoding="utf-8")

            for target in ("codex", "hermes"):
                destination = destination_root / target
                generate_adapter(source_root, target, destination)
                self.assertFalse((destination / "app").exists(), target)
                self.assertFalse((destination / "app" / "backend").exists(), target)
                self.assertFalse((destination / "backend").exists(), target)
                self.assertFalse((destination / ".research").exists(), target)
                self.assertFalse(
                    any(path.name == app_marker.name for path in destination.rglob("*")),
                    target,
                )
                self.assertFalse(
                    any(path.name == app_backend_marker.name for path in destination.rglob("*")),
                    target,
                )
                self.assertFalse(
                    any(path.name == backend_marker.name for path in destination.rglob("*")),
                    target,
                )
                self.assertFalse(
                    any(path.name == research_marker.name for path in destination.rglob("*")),
                    target,
                )
                self.assertTrue(
                    any(path.name == "SKILL.md" for path in destination.rglob("SKILL.md")),
                    target,
                )


if __name__ == "__main__":
    unittest.main()
