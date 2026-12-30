"""Run the production scoring path on validation.tsv only."""

import os
import subprocess
import tempfile
from pathlib import Path

from corpus import HERE, library, populate

with tempfile.TemporaryDirectory(prefix="skeel-validation-") as root:
    populate(Path(root) / "skills", library(100))
    subprocess.run(
        [
            "cargo",
            "test",
            "--locked",
            "--manifest-path",
            "src-tauri/Cargo.toml",
            "--lib",
            "discovery::tests::calibration_grid",
            "--",
            "--ignored",
            "--nocapture",
        ],
        cwd=HERE.parents[1],
        check=True,
        env={**os.environ, "SKEEL_VALIDATION_ROOT": root, "SKEEL_HOME": root},
    )
