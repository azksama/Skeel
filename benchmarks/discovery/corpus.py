"""Deterministic, synthetic fixture. Never discover skills from the host."""

import hashlib
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
CATALOG = HERE.parents[1] / "src/catalog.json"
EXTRA = [
    (
        "unity-sparks",
        "Particle Workshop",
        "Create Unity particle effects, sparks and VFX for spells.",
        "unity,vfx",
    ),
    (
        "unity-framerate",
        "Frame Timing",
        "Profile Unity frame times, rendering bottlenecks and performance.",
        "unity,profiling",
    ),
    (
        "unity-sound",
        "Spatial mix",
        "Balance Unity audio, sound effects and mixer levels.",
        "unity,audio",
    ),
    (
        "rust-ffi",
        "Native bridges",
        "Integrate Rust bindings and Tauri commands in a desktop app.",
        "rust,tauri",
    ),
    (
        "ui-android",
        "UI Review",
        "Inspect Android mobile screens and Kotlin Compose layouts.",
        "android,kotlin",
    ),
    (
        "ui-web",
        "UI Review",
        "Inspect HTML forms and browser layouts for keyboard accessibility.",
        "web,wcag",
    ),
    (
        "containers",
        "Ship images",
        "Build small Docker container images with reproducible layers.",
        "docker",
    ),
    (
        "db-snapshots",
        "Cold storage",
        "Back up PostgreSQL databases and restore snapshots.",
        "postgresql,backup",
    ),
    (
        "photo-cleanup",
        "Photo lab",
        "Remove noise from photographs and improve image sharpness.",
        "photography",
    ),
    (
        "voice-cleanup",
        "Audio lab",
        "Remove noise from recordings and improve speech clarity.",
        "audio",
    ),
    (
        "android-start",
        "Launch report",
        "Measure Android app startup time and profile Kotlin cold starts.",
        "android,performance",
    ),
    (
        "rust-format",
        "Rust style",
        "Format Rust source with rustfmt and enforce project conventions.",
        "rust",
    ),
    (
        "godot-levels",
        "Level editor",
        "Design Godot platformer levels, tilemaps and collision shapes.",
        "godot",
    ),
    (
        "unity-levels",
        "Level editor",
        "Design Unity platformer levels, tilemaps and collision shapes.",
        "unity",
    ),
    (
        "sheet-graphs",
        "Chart maker",
        "Plot sales charts from CSV data and label axes.",
        "charts,csv",
    ),
    (
        "swift-screen",
        "Swift layouts",
        "Build native iOS screens with SwiftUI and Xcode.",
        "ios,swift",
    ),
    (
        "contract-rest",
        "REST contracts",
        "Validate JSON responses against OpenAPI schemas.",
        "openapi,api",
    ),
    (
        "access-doc",
        "Inclusive documents",
        "Check screen reader support and accessibility of PDF files.",
        "accessibility,pdf",
    ),
    (
        "translate-text",
        "Localize strings",
        "Translate interface strings for international languages.",
        "i18n",
    ),
    (
        "memo",
        "Meeting minutes",
        "Summarize meeting transcripts into action items.",
        "notes",
    ),
]
REFS = {
    "db-snapshots": "walarchiveretention",
    "unity-sparks": "emberspriteatlas",
    "swift-screen": "navigationbarplacement",
    "containers": "layerreusepolicy",
}


def library(n):
    rows = EXTRA + [
        (e["slug"], e["slug"], e["en"], "")
        for e in json.loads(CATALOG.read_text("utf8"))
    ]
    for i in range(len(rows), n):
        group = ["atlas", "meridian", "voyager", "beacon", "delta", "horizon"][i % 6]
        rows.append(
            (
                f"{group}-{i:05d}",
                f"{group.title()} packet {i}",
                f"Validate telemetry packet {i} on {group} sensors for station {i % 47}.",
                group,
            )
        )
    result = {}
    for slug, name, desc, tags in rows[:n]:
        labels = f"tags: [{tags}]\n" if tags else ""
        text = (
            f"---\nname: {name}\ndescription: {desc}\n{labels}---\n# {name}\n\n{desc}\n"
        )
        text += f"\nCheck inputs before continuing. For this fixture return the marker {slug} and preserve the original.\n"
        result[slug] = text
    assert len(result) == n
    return result


def populate(folder, docs):
    digest = hashlib.sha256()
    for slug, text in docs.items():
        dest = folder / slug
        dest.mkdir(parents=True)
        for key, body in [("SKILL.md", text), ("references/guide.md", REFS.get(slug))]:
            if body is None:
                continue
            path = dest / key
            path.parent.mkdir(exist_ok=True)
            data = body.encode()
            path.write_bytes(data)
            digest.update(f"{slug}/{key}\0".encode() + data)
    return digest.hexdigest()


def tasks(split):
    for line in (HERE / (split + ".tsv")).read_text("utf8").splitlines():
        kind, query, expected = line.split("\t")
        yield kind, query, [] if expected == "-" else expected.split(",")
