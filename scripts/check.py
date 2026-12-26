"""
###########################################################################
Run the release checks and stop at the first failure.

Each run saves its logs and checks.json in a new directory under tmp/.

License:
    SPDX-FileCopyrightText: 2026 Tariq Hattab
    SPDX-FileContributor: Tariq Hattab
    SPDX-License-Identifier: MIT OR Apache-2.0
###########################################################################
"""

import argparse
import datetime
import json
import os
import subprocess
import sys
import time
import uuid
from collections import deque
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def main() -> int:
    parser = argparse.ArgumentParser(
        description=(__doc__ or "").strip("#\n").partition("\n")[0]
    )
    parser.add_argument(
        "--clippy-only",
        action="store_true",
        help="run only the Clippy check",
    )
    parser.add_argument(
        "--offline",
        action="store_true",
        help="pass --offline to Cargo (set NEUROIMG_ARCHIVE_DIR for local native sources)",
    )
    parser.add_argument(
        "--report-dir",
        type=Path,
        help="new folder for the logs (default: tmp/checks-<time>-<id>)",
    )
    args = parser.parse_args()

    stamp = datetime.datetime.now(datetime.timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    report = args.report_dir or ROOT / "tmp" / f"checks-{stamp}-{uuid.uuid4().hex[:8]}"
    report = report.resolve()
    report.mkdir(parents=True, exist_ok=False)

    options = ["--locked", *(["--offline"] if args.offline else [])]
    commands = [
        (
            "dependencies",
            [
                "cargo",
                "deny",
                "--locked",
                *(["--offline"] if args.offline else []),
                "--config",
                ".github/config/deny.toml",
                "check",
            ],
        ),
        ("rust-format", ["cargo", "fmt", "--all", "--check"]),
        (
            "clippy",
            [
                "cargo",
                "clippy",
                "--release",
                *options,
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ],
        ),
        ("tests", ["cargo", "test", "--release", *options]),
        ("rustdoc", ["cargo", "doc", "--release", *options, "--no-deps"]),
        (
            "prose",
            [
                sys.executable,
                "scripts/prose_lint.py",
                "full",
                "--json",
                str(report / "prose.json"),
            ],
        ),
    ]
    native = sorted(
        str(path.relative_to(ROOT))
        for folder in ("src", "build")
        for path in (ROOT / folder).rglob("*")
        if path.is_file()
        and path.suffix in {".c", ".h", ".cc", ".cpp", ".cxx", ".hpp", ".inc"}
    )
    if native:
        commands.insert(
            2,
            (
                "native-format",
                [
                    "clang-format",
                    "--style=file:.github/config/.clang-format",
                    "--dry-run",
                    "--Werror",
                    *native,
                ],
            ),
        )

    env = os.environ.copy()
    if args.clippy_only:
        commands = [item for item in commands if item[0] == "clippy"]
    env["CLIPPY_CONF_DIR"] = str(ROOT / ".github/config")
    env["RUSTDOCFLAGS"] = (env.get("RUSTDOCFLAGS", "") + " -D warnings").strip()
    results = []
    for name, command in commands:
        print(f"Checking {name}", flush=True)
        started = time.perf_counter()
        with (
            (report / f"{name}.stdout.log").open("x", encoding="utf-8") as out,
            (report / f"{name}.stderr.log").open("x", encoding="utf-8") as err,
        ):
            try:
                code = subprocess.run(
                    command, cwd=ROOT, env=env, stdout=out, stderr=err
                ).returncode
            except OSError as error:
                err.write(str(error) + "\n")
                code = 127
        results.append(
            {
                "check": name,
                "command": command,
                "exit": code,
                "seconds": time.perf_counter() - started,
            }
        )
        if name == "prose" and code == 0:
            findings = json.loads((report / "prose.json").read_text(encoding="utf-8"))
            if findings["alerts"]:
                results[-1]["exit"] = code = 1
        summary = {
            "passed": code == 0 and len(results) == len(commands),
            "checks": results,
        }
        (report / "checks.json").write_text(
            json.dumps(summary, indent=2), encoding="utf-8"
        )
        if code:
            for stream in ("stdout", "stderr"):
                with (report / f"{name}.{stream}.log").open(
                    encoding="utf-8", errors="replace"
                ) as log:
                    sys.stderr.writelines(deque(log, maxlen=120))
            if name == "prose" and (report / "prose.json").is_file():
                for alert in json.loads(
                    (report / "prose.json").read_text(encoding="utf-8")
                )["alerts"][:50]:
                    print(alert, file=sys.stderr)
            print(f"{name} failed; reports: {report}", file=sys.stderr)
            return code if 0 < code < 256 else 1
    print(f"Checks passed; reports: {report}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
