"""
###########################################################################
Test a public Hugging Face dataset at a fixed revision.

NEUROIMG_TEST_DATA_REPOSITORY takes a dataset ID such as organization/dataset.
NEUROIMG_TEST_DATA_REVISION requires a full 40-character commit hash.
Downloads stay in tmp/external-data/<commit>/.

License:
    SPDX-FileCopyrightText: 2026 Tariq Hattab
    SPDX-FileContributor: Tariq Hattab
    SPDX-License-Identifier: MIT OR Apache-2.0
###########################################################################
"""

import os
import subprocess
from pathlib import Path

from huggingface_hub import snapshot_download

ROOT = Path(__file__).resolve().parent.parent


def main() -> None:
    repository = os.environ["NEUROIMG_TEST_DATA_REPOSITORY"]
    revision = os.environ["NEUROIMG_TEST_DATA_REVISION"]
    if len(revision) != 40 or any(c not in "0123456789abcdef" for c in revision):
        raise ValueError(
            "The test data revision must be a complete lowercase Git commit"
        )
    if len(repository.split("/")) != 2 or any(
        not part or part in {".", ".."} for part in repository.split("/")
    ):
        raise ValueError("Expected a Hugging Face owner/dataset identifier")
    folder = snapshot_download(
        repo_id=repository,
        repo_type="dataset",
        revision=revision,
        local_dir=ROOT / "tmp" / "external-data" / revision,
        token=False,
    )
    env = os.environ.copy()
    env["NEUROIMG_TEST_DATA"] = folder
    subprocess.run(
        [
            "cargo",
            "test",
            "--release",
            "--locked",
            "--test",
            "external_data",
            "--",
            "--ignored",
        ],
        cwd=ROOT,
        env=env,
        check=True,
    )


if __name__ == "__main__":
    main()
