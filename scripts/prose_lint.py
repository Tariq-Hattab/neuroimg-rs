"""
###########################################################################
Check prose, spelling and local links.

The full command reports findings as JSON. The release checks treat every
finding as a failure. The links command returns the exit code from lychee.

Adapted from scripts/python/src/hdf5_pure_scripts/prose.py in hdf5-pure.

License:
    SPDX-FileCopyrightText: 2026 Tariq Hattab
    SPDX-FileCopyrightText: 2026 The hdf5-pure Authors
    SPDX-FileContributor: Tariq Hattab
    SPDX-License-Identifier: MIT OR Apache-2.0
###########################################################################
"""

import argparse
import hashlib
import io
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import tarfile
import urllib.request
import zipfile
from collections import Counter
from collections.abc import Iterable, Sequence
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEPS = ROOT / ".deps"
VALE_CONFIG = ROOT / ".github/config/vale.ini"
TYPOS_CONFIG = ROOT / ".github/config/typos.toml"
LYCHEE_CONFIG = ROOT / ".github/config/lychee.toml"
STYLES = ROOT / ".github" / "vale" / "styles"

# Release assets by (system, machine): file name and SHA256 from the release page.
VALE_VERSION = "3.20.0"
_VALE_URL = "https://github.com/vale-cli/vale/releases/download/v{v}/{name}"
_VALE_ASSETS = {
    ("windows", "x86_64"): (
        "vale_3.20.0_Windows_64-bit.zip",
        "189b3511813a428f08a2be0d7692e50dd6e90dd81b2f8e04dbfbfe42cafd9980",
    ),
    ("windows", "arm64"): (
        "vale_3.20.0_Windows_arm64.zip",
        "397cf247252f205145c991b339031a39d02d947d97ac48e6516bb62118ed411f",
    ),
    ("linux", "x86_64"): (
        "vale_3.20.0_Linux_64-bit.tar.gz",
        "f59e7030c5d4ace6cf915497d0d076a1699d61e876142765963237e6867c9712",
    ),
    ("linux", "arm64"): (
        "vale_3.20.0_Linux_arm64.tar.gz",
        "d49e89479a40dbe6a6fe44a2963abef0ee39d89453f3c7100bdd1c5dd0708961",
    ),
    ("darwin", "x86_64"): (
        "vale_3.20.0_macOS_64-bit.tar.gz",
        "8d51cbe9ca6274fade890fc943b30dc564071dcb8fd8814abce2d0dca37fbba7",
    ),
    ("darwin", "arm64"): (
        "vale_3.20.0_macOS_arm64.tar.gz",
        "6b32df1a7d7b2ab01c07c1c4dd5fd84d775ac7a8f4101084cb5cc7df76bdc65e",
    ),
}
TYPOS_VERSION = "1.51.1"
_TYPOS_URL = "https://github.com/crate-ci/typos/releases/download/v{v}/{name}"
_TYPOS_ASSETS = {
    ("windows", "x86_64"): (
        "typos-v1.51.1-x86_64-pc-windows-msvc.zip",
        "518f759fba43205f17a717656054c1d25bc883455a6296989e9d021c6edb7c59",
    ),
    ("windows", "arm64"): (
        "typos-v1.51.1-aarch64-pc-windows-msvc.zip",
        "b149fbe092d658d20c0ed40f326a25ebd382f3f2bc27a1526357672bfecdef6d",
    ),
    ("linux", "x86_64"): (
        "typos-v1.51.1-x86_64-unknown-linux-musl.tar.gz",
        "93c301fd4120ff076e2cc2a6d6a61cab4a4bdb81899287c0938b452e56d1f454",
    ),
    ("linux", "arm64"): (
        "typos-v1.51.1-aarch64-unknown-linux-musl.tar.gz",
        "2ac5e37b3236b3c07dec5cdf1527acf143aec4674a6089b0bf424d021b35e099",
    ),
    ("darwin", "x86_64"): (
        "typos-v1.51.1-x86_64-apple-darwin.tar.gz",
        "f3451079971633a7f769fb958fe06b0d64b5f1dc46df0854aa1ddb9a6f4031d6",
    ),
    ("darwin", "arm64"): (
        "typos-v1.51.1-aarch64-apple-darwin.tar.gz",
        "316d50a32c3726a80ab39c6d12141b70080498973c5e8a9b068b12cde78b10c1",
    ),
}
LYCHEE_VERSION = "0.24.2"
_LYCHEE_URL = (
    "https://github.com/lycheeverse/lychee/releases/download/lychee-v{v}/{name}"
)
_LYCHEE_ASSETS = {
    ("windows", "x86_64"): (
        "lychee-x86_64-pc-windows-msvc.zip",
        "32975d1493ee1a975d6bb41e4fb56fe419cb442ded628bb772ba2e614acfacad",
    ),
    ("linux", "x86_64"): (
        "lychee-x86_64-unknown-linux-musl.tar.gz",
        "73657a111819a30c47c08352896796f23d64e4eb2b3ed39b6d32149241566fc5",
    ),
    ("linux", "arm64"): (
        "lychee-aarch64-unknown-linux-musl.tar.gz",
        "5d0b0e3aeab240f41920c633a6eaf97599be6eedda034b36e858ede7dba5e535",
    ),
    ("darwin", "x86_64"): (
        "lychee-x86_64-apple-darwin.tar.gz",
        "887503a9cff667d322b8d0892b40bf49976eb9507af8483220a3706cdad55978",
    ),
    ("darwin", "arm64"): (
        "lychee-aarch64-apple-darwin.tar.gz",
        "c9d3740ea2d891854d37116c9fba840f37b6e7c89d330e7db84ac333631c4977",
    ),
}
_SLOP_URL = "https://github.com/Syntaf/vale-llm-slop/releases/download/v0.1.0/Slop.zip"
_SLOP_SHA256 = "bc5cd6a27f6e8e90285787b9908a597a4c779f1bf75dba9f071872fdec2f874d"

# Vale reads these whole and extracts comments and docstrings from source itself.
WHOLE_SUFFIXES = (".md", ".rs", ".py")
# These are linted through `comment_text`, one comment marker per suffix.
COMMENT_MARKERS = {
    ".inc": "//",
    ".hpp": "//",
    ".cxx": "//",
    ".cpp": "//",
    ".cc": "//",
    ".h": "//",
    ".c": "//",
    ".toml": "#",
    ".yml": "#",
    ".yaml": "#",
}
# Never linted: third-party text and the Vale rule files, which quote the patterns they flag.
EXCLUDED_PREFIX = ".github/vale/"

COMMENT_MAX_LINES = 3
COMMENT_CHECK = "Neuroimg.CommentLength"
TYPOS_CHECK = "typos"
# typos exits with 2 when it finds a typo.
_TYPOS_EXITS = (0, 2)

_BATCH = 200


def _host() -> tuple[str, str]:
    system = platform.system().lower()
    machine = platform.machine().lower()
    machine = {"amd64": "x86_64", "aarch64": "arm64"}.get(machine, machine)
    return system, machine


def _download_verified(url: str, sha256: str) -> bytes:
    with urllib.request.urlopen(url, timeout=120) as response:
        data = response.read()
    digest = hashlib.sha256(data).hexdigest()
    if digest != sha256:
        raise SystemExit(f"error: {url}: SHA256 {digest}, pinned {sha256}")
    return data


def _extract_member(archive: bytes, name: str, wanted: str) -> bytes:
    """The bytes of the archive member whose base name is `wanted`."""
    if name.endswith(".zip"):
        with zipfile.ZipFile(io.BytesIO(archive)) as handle:
            for member in handle.namelist():
                if member.rsplit("/", 1)[-1] == wanted:
                    return handle.read(member)
    else:
        with tarfile.open(fileobj=io.BytesIO(archive), mode="r:gz") as handle:
            for member in handle.getmembers():
                if member.isfile() and member.name.rsplit("/", 1)[-1] == wanted:
                    extracted = handle.extractfile(member)
                    if extracted is not None:
                        return extracted.read()
    raise SystemExit(f"error: {name} has no {wanted}")


@dataclass(frozen=True)
class Tool:
    name: str
    version: str
    url: str
    assets: dict[tuple[str, str], tuple[str, str]]

    @property
    def executable(self) -> str:
        return self.name + (".exe" if os.name == "nt" else "")

    @property
    def installed(self) -> Path:
        return DEPS / self.name / self.version / self.executable

    def install(self) -> Path:
        asset = self.assets.get(_host())
        if asset is None:
            raise SystemExit(
                f"error: no pinned {self.name} {self.version} build for {_host()}"
            )
        name, sha256 = asset
        print(f"installing {self.name} {self.version} from {name}", file=sys.stderr)
        archive = _download_verified(self.url.format(v=self.version, name=name), sha256)
        self.installed.parent.mkdir(parents=True, exist_ok=True)
        self.installed.write_bytes(_extract_member(archive, name, self.executable))
        self.installed.chmod(0o755)
        return self.installed

    def locate(self) -> str:
        """The pinned binary under `.deps/`, else one on PATH at the pinned version,
        else a fresh install."""
        if self.installed.is_file():
            return str(self.installed)
        found = shutil.which(self.name)
        if found is not None and self.version in _version_output(found):
            return found
        return str(self.install())


def _version_output(binary: str) -> str:
    try:
        return subprocess.run(
            [binary, "--version"], capture_output=True, text=True, check=True
        ).stdout
    except (OSError, subprocess.CalledProcessError):
        return ""


VALE = Tool("vale", VALE_VERSION, _VALE_URL, _VALE_ASSETS)
TYPOS = Tool("typos", TYPOS_VERSION, _TYPOS_URL, _TYPOS_ASSETS)
LYCHEE = Tool("lychee", LYCHEE_VERSION, _LYCHEE_URL, _LYCHEE_ASSETS)


def install_slop() -> None:
    archive = _download_verified(_SLOP_URL, _SLOP_SHA256)
    with zipfile.ZipFile(io.BytesIO(archive)) as handle:
        for member in handle.namelist():
            parts = member.split("/")
            if member.endswith("/") or parts[0] != "Slop" or ".." in parts:
                continue
            target = STYLES.joinpath(*parts)
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(handle.read(member))


def _ensure_slop() -> None:
    if not (STYLES / "Slop").is_dir():
        install_slop()


# --- Files -----------------------------------------------------------------


def tracked_files() -> list[str]:
    """Paths that Git tracks, relative to the project root."""
    if not (ROOT / ".git").exists():
        return []
    result = subprocess.run(
        ["git", "ls-files", "--cached", "-z"], cwd=ROOT, capture_output=True, check=True
    )
    return [path.decode("utf-8") for path in result.stdout.split(b"\0") if path]


def comment_marker(path: str) -> str | None:
    """`whole`, a comment marker, or None when the path is not linted."""
    if path.startswith(EXCLUDED_PREFIX):
        return None
    if path.endswith(WHOLE_SUFFIXES):
        return "whole"
    for suffix, marker in COMMENT_MARKERS.items():
        if path.endswith(suffix):
            return marker
    return None


def comment_text(source: str, marker: str) -> str:
    """`source` with every non-comment line blanked, keeping line numbers."""
    pattern = re.compile(r"^\s*" + re.escape(marker) + r"+(?![{}!])[ ]?(.*)$")
    kept = []
    for number, line in enumerate(source.splitlines(), start=1):
        if number == 1 and line.startswith("#!"):
            kept.append("")
            continue
        found = pattern.match(line)
        kept.append("" if found is None else found.group(1))
    return "\n".join(kept) + "\n"


# --- Alerts ----------------------------------------------------------------


@dataclass(frozen=True)
class Alert:
    where: str
    line: int
    column: int
    severity: str
    check: str
    message: str
    commit: bool = False
    last_line: int = 0

    def listing(self) -> str:
        return f"{self.where}:{self.line}:{self.column}: {self.severity} {self.check}: {self.message}"

    def annotation(self) -> str:
        kind = "error" if self.severity == "error" else "warning"
        if self.commit:
            return f"::{kind} title=commit {self.where}::{self.check}: {self.message}"
        return (
            f"::{kind} file={self.where},line={self.line}::{self.check}: {self.message}"
        )


def _vale_args() -> list[str]:
    return [f"--config={VALE_CONFIG}", "--no-exit", "--output=JSON"]


def _try_run(
    argv: Sequence[str], stdin: str | None = None
) -> subprocess.CompletedProcess:
    return subprocess.run(
        list(argv),
        cwd=ROOT,
        input=stdin,
        capture_output=True,
        text=True,
        encoding="utf-8",
    )


def _run(
    argv: Sequence[str], stdin: str | None = None, accepted: Sequence[int] = (0,)
) -> str:
    result = _try_run(argv, stdin)
    if result.returncode not in accepted:
        sys.stderr.write(result.stderr)
        raise SystemExit(f"error: {Path(argv[0]).name} exited {result.returncode}")
    return result.stdout


def parse_vale(
    output: str, where: str | None = None, commit: bool = False
) -> list[Alert]:
    if not output.strip():
        return []
    found = []
    for key, entries in json.loads(output).items():
        path = (
            where
            if where is not None
            else Path(key).resolve().relative_to(ROOT).as_posix()
        )
        for entry in entries:
            found.append(
                Alert(
                    path,
                    int(entry["Line"]),
                    int(entry["Span"][0]),
                    str(entry["Severity"]),
                    str(entry["Check"]),
                    str(entry["Message"]),
                    commit,
                )
            )
    return found


def vale_text(vale: str, path: str, text: str) -> list[Alert]:
    """Vale over `text` as the file `path`, through standard input."""
    kind = comment_marker(path)
    if kind == "whole":
        ext = Path(path).suffix
    else:
        ext = ".cmt"
        text = comment_text(text, kind or "#")
    argv = [vale, *_vale_args(), f"--ext={ext}"]
    result = _try_run(argv, stdin=text)
    if result.returncode != 0:
        reason = result.stderr.strip().splitlines()
        message = "Vale could not parse the file: " + (
            reason[-1] if reason else "no detail"
        )
        return [Alert(path, 1, 1, "error", "Neuroimg.ParseError", message)]
    return parse_vale(result.stdout, where=path)


def vale_files(vale: str, paths: Sequence[str]) -> list[Alert]:
    """Vale over working-tree files: whole files in batches, comments one by one.

    A batch Vale fails on is retried file by file through `vale_text`.
    """
    alerts: list[Alert] = []
    whole = [path for path in paths if comment_marker(path) == "whole"]
    for start in range(0, len(whole), _BATCH):
        batch = whole[start : start + _BATCH]
        result = _try_run([vale, *_vale_args(), *batch])
        if result.returncode == 0:
            alerts.extend(parse_vale(result.stdout))
        else:
            for path in batch:
                alerts.extend(vale_text(vale, path, _read(path)))
    for path in paths:
        if comment_marker(path) not in (None, "whole"):
            alerts.extend(vale_text(vale, path, _read(path)))
    return alerts


def _read(path: str) -> str:
    return (ROOT / path).read_bytes().decode("utf-8", errors="replace")


_COMMENT_LINE = {
    ".rs": re.compile(r"^\s*//(?!!)/?\s?(.*)$"),
}
for _suffix, _marker in COMMENT_MARKERS.items():
    if _marker == "//":
        _COMMENT_LINE[_suffix] = re.compile(r"^\s*//\s?(.*)$")
_HASH_LINE = re.compile(r"^\s*#(?![!\[])\s?(.*)$")
_STRUCTURE = re.compile(r"^(?:#+\s|```|~~~)")
_LICENSE = re.compile(r"SPDX-License-Identifier|Copyright", re.IGNORECASE)


def long_comment_alerts(path: str, text: str) -> list[Alert]:
    """Comment blocks whose leading prose runs past COMMENT_MAX_LINES lines.

    Counting stops at a rustdoc heading or a code fence, skips blank comment lines,
    and exempts license headers and Rust inner doc comments (`//!`).
    """
    suffix = Path(path).suffix
    pattern = _COMMENT_LINE.get(suffix)
    if suffix == ".py" or (pattern is None and comment_marker(path) == "#"):
        pattern = _HASH_LINE
    if pattern is None:
        return []
    alerts = []
    block: list[tuple[int, str]] = []
    lines = text.splitlines()
    for number, line in enumerate([*lines, ""], start=1):
        found = (
            pattern.match(line) if not (number == 1 and line.startswith("#!")) else None
        )
        if found is not None:
            block.append((number, found.group(1).rstrip()))
            continue
        if block:
            alerts.extend(_block_length_alerts(path, block))
            block = []
    return alerts


def _block_length_alerts(path: str, block: list[tuple[int, str]]) -> list[Alert]:
    if any(_LICENSE.search(body) for _, body in block):
        return []
    prose = 0
    for _, body in block:
        if _STRUCTURE.match(body):
            break
        if body.strip():
            prose += 1
    if prose <= COMMENT_MAX_LINES:
        return []
    first, last = block[0][0], block[-1][0]
    message = (
        f"Comment of {prose} prose lines (lines {first}-{last}): state the rule in one or "
        "two lines. Background goes in the docs or the changelog."
    )
    return [Alert(path, first, 1, "error", COMMENT_CHECK, message, last_line=last)]


def typos_text(typos: str, path: str, text: str) -> list[Alert]:
    """typos over `text` on standard input, reported against `path`."""
    output = _run(
        [typos, f"--config={TYPOS_CONFIG}", "--format=json", "-"],
        stdin=text,
        accepted=_TYPOS_EXITS,
    )
    return _parse_typos(output, where=path)


def typos_included(typos: str, paths: Sequence[str]) -> set[str]:
    """The paths the typos config does not exclude.

    The paths go in batches, so a large commit stays under the Windows
    command-line length limit.
    """
    present = [path for path in paths if (ROOT / path).is_file()]
    included: set[str] = set()
    for start in range(0, len(present), _BATCH):
        batch = present[start : start + _BATCH]
        listed = _run(
            [typos, f"--config={TYPOS_CONFIG}", "--files", "--force-exclude", *batch]
        )
        included.update(
            Path(line).as_posix().removeprefix("./") for line in listed.splitlines()
        )
    return included


def _parse_typos(output: str, where: str | None = None) -> list[Alert]:
    found = []
    for line in output.splitlines():
        if not line.strip():
            continue
        entry = json.loads(line)
        if entry.get("type") != "typo":
            continue
        path = (
            where
            if where is not None
            else Path(entry["path"]).as_posix().removeprefix("./")
        )
        corrections = ", ".join(entry.get("corrections") or []) or "no correction"
        found.append(
            Alert(
                path,
                int(entry.get("line_num", 0)),
                int(entry.get("byte_offset", 0)) + 1,
                "error",
                TYPOS_CHECK,
                f"'{entry['typo']}' should be {corrections}",
            )
        )
    return found


def typos_tree(typos: str, paths: Sequence[str]) -> list[Alert]:
    output = _run(
        [
            typos,
            f"--config={TYPOS_CONFIG}",
            "--format=json",
            "--force-exclude",
            "--file-list",
            "-",
        ],
        stdin="\n".join(paths) + "\n",
        accepted=_TYPOS_EXITS,
    )
    return _parse_typos(output)


# --- Diffs and commits -----------------------------------------------------

_DIFF_FILE = re.compile(r'^\+\+\+ "?b/(.*?)"?$')
_DIFF_HUNK = re.compile(r"^@@ -\S+ \+(\d+)(?:,(\d+))? @@")
DIFF_ARGS = (
    "-c",
    "core.quotePath=false",
    "diff",
    "--no-color",
    "--no-ext-diff",
    "--src-prefix=a/",
    "--dst-prefix=b/",
    "-U0",
    "--diff-filter=AMR",
)


def added_lines(diff: str) -> dict[str, set[int]]:
    """Line numbers each file gains in a `git diff -U0` text."""
    added: dict[str, set[int]] = {}
    current = None
    for line in diff.splitlines():
        header = _DIFF_FILE.match(line)
        if header is not None:
            current = header.group(1)
            continue
        hunk = _DIFF_HUNK.match(line)
        if hunk is None or current is None:
            continue
        start = int(hunk.group(1))
        count = 1 if hunk.group(2) is None else int(hunk.group(2))
        if count:
            added.setdefault(current, set()).update(range(start, start + count))
    return added


def keep_added(alerts: Iterable[Alert], added: dict[str, set[int]]) -> list[Alert]:
    """Alerts on added lines. A long comment block counts when any of its lines is added."""
    kept = []
    for alert in alerts:
        lines = added.get(alert.where, set())
        if lines & set(range(alert.line, max(alert.line, alert.last_line) + 1)):
            kept.append(alert)
    return kept


def _git(args: Sequence[str]) -> str:
    return subprocess.run(
        ["git", *args], cwd=ROOT, capture_output=True, check=True
    ).stdout.decode("utf-8", errors="replace")


_SCISSORS = "# ------------------------ >8 ------------------------"


def clean_message(raw: str) -> str:
    """The message git records: comment lines and everything below the scissors removed."""
    kept = []
    for line in raw.replace("\r\n", "\n").split("\n"):
        if line == _SCISSORS:
            break
        if not line.startswith("#"):
            kept.append(line)
    return "\n".join(kept).strip("\n") + "\n"


def lint_message(vale: str, where: str, message: str) -> list[Alert]:
    if not message.strip():
        return []
    output = _run([vale, *_vale_args(), "--ext=.commit"], stdin=message)
    return parse_vale(output, where=where, commit=True)


# --- Commands --------------------------------------------------------------


def lint_contents(contents: dict[str, str], added: dict[str, set[int]]) -> list[Alert]:
    vale = VALE.locate()
    typos = TYPOS.locate()
    _ensure_slop()
    spelled = typos_included(typos, list(contents))
    alerts: list[Alert] = []
    for path, text in contents.items():
        if comment_marker(path) is not None:
            alerts.extend(vale_text(vale, path, text))
            alerts.extend(long_comment_alerts(path, text))
        if path in spelled:
            alerts.extend(typos_text(typos, path, text))
    return keep_added(alerts, added)


def report(alerts: Sequence[Alert], label: str) -> int:
    github = bool(os.environ.get("GITHUB_ACTIONS"))
    for alert in alerts:
        print(alert.annotation() if github else alert.listing())
    errors = sum(1 for alert in alerts if alert.severity == "error")
    print(f"prose lint ({label}): {errors} errors, {len(alerts) - errors} warnings")
    return 1 if errors else 0


def cmd_staged() -> int:
    added = added_lines(_git([*DIFF_ARGS, "--cached"]))
    contents = {path: _git(["show", f":{path}"]) for path in added}
    return report(lint_contents(contents, added), f"{len(added)} staged files")


def cmd_added(base: str) -> int:
    merge_base = _git(["merge-base", base, "HEAD"]).strip()
    added = added_lines(_git([*DIFF_ARGS, merge_base]))
    contents = {path: _read(path) for path in added if (ROOT / path).is_file()}
    alerts = lint_contents(contents, added)
    vale = VALE.locate()
    log = _git(["log", "--no-merges", "--format=%h%x09%B%x00", f"{base}..HEAD"])
    for record in log.split("\0"):
        short, tab, message = record.lstrip("\n").partition("\t")
        if tab and not message.startswith("fixup! "):
            alerts.extend(lint_message(vale, short, message))
    return report(alerts, f"{len(added)} files since {base}")


def cmd_commit_msg(path: str) -> int:
    message = clean_message(Path(path).read_bytes().decode("utf-8", errors="replace"))
    _ensure_slop()
    alerts = lint_message(VALE.locate(), "message", message)
    alerts.extend(typos_text(TYPOS.locate(), "message", message))
    return report(alerts, "commit message")


def tree_files(typos: str) -> list[str]:
    """Tracked files plus the untracked ones .gitignore keeps, hidden folders included."""
    walked = _run(
        [typos, f"--config={TYPOS_CONFIG}", "--files", "--hidden", "--force-exclude"]
    ).splitlines()
    found = {Path(path).as_posix().removeprefix("./") for path in walked}
    # Outside a Git checkout, typos misses the literal root files in .gitignore.
    if not (ROOT / ".git").exists():
        rules = (ROOT / ".gitignore").read_text(encoding="utf-8").splitlines()
        found.difference_update(rule[1:] for rule in rules if rule.startswith("/"))
    found.update(tracked_files())
    return sorted(path for path in found if (ROOT / path).is_file())


def cmd_full(json_out: str | None) -> int:
    paths = tree_files(TYPOS.locate())
    linted = [path for path in paths if comment_marker(path) is not None]
    vale = VALE.locate()
    _ensure_slop()
    alerts = vale_files(vale, linted)
    for path in linted:
        alerts.extend(long_comment_alerts(path, _read(path)))
    alerts.extend(typos_tree(TYPOS.locate(), paths))
    by_rule = Counter(alert.check for alert in alerts)
    by_file = Counter(alert.where for alert in alerts)
    print(f"files linted: {len(linted)} (Vale), typos over {len(paths)} files")
    for check, count in sorted(by_rule.items(), key=lambda item: (-item[1], item[0])):
        print(f"{count:8d}  {check}")
    print(f"{len(alerts):8d}  total in {len(by_file)} files")
    if json_out:
        summary = {
            "vale": VALE_VERSION,
            "typos": TYPOS_VERSION,
            "files_linted": len(linted),
            "by_rule": dict(by_rule),
            "top_files": by_file.most_common(25),
            "alerts": [alert.listing() for alert in alerts],
        }
        Path(json_out).parent.mkdir(parents=True, exist_ok=True)
        Path(json_out).write_bytes(json.dumps(summary, indent=1).encode("utf-8"))
    return 0


def cmd_links() -> int:
    lychee = LYCHEE.locate()
    docs = [
        path
        for path in tree_files(TYPOS.locate())
        if path.endswith(".md") and comment_marker(path) is not None
    ]
    result = subprocess.run(
        [
            lychee,
            f"--config={LYCHEE_CONFIG}",
            "--offline",
            "--format=compact",
            "--files-from",
            "-",
        ],
        cwd=ROOT,
        input="\n".join(docs) + "\n",
        text=True,
        encoding="utf-8",
    )
    print(f"lychee exit {result.returncode} over {len(docs)} Markdown files")
    return result.returncode


def main() -> None:
    parser = argparse.ArgumentParser(
        description=(__doc__ or "").strip("#\n").partition("\n")[0],
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    sub = parser.add_subparsers(dest="cmd", required=True)
    sub.add_parser(
        "install", help="place the pinned Vale, typos, lychee and Slop style"
    )
    sub.add_parser("staged", help="check the staged added lines")
    message = sub.add_parser("commit-msg", help="check a commit message file")
    message.add_argument("file")
    added = sub.add_parser("added", help="check the added lines and commits since BASE")
    added.add_argument("base", nargs="?", default="origin/main")
    full = sub.add_parser(
        "full", help="check every file that Git does not ignore, exit 0"
    )
    full.add_argument("--json", help="write the alert listing and counts here")
    sub.add_parser("links", help="check local links in Markdown files")
    args = parser.parse_args()
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    if args.cmd == "install":
        for tool in (VALE, TYPOS, LYCHEE):
            tool.install()
        install_slop()
        sys.exit(0)
    if args.cmd == "staged":
        sys.exit(cmd_staged())
    if args.cmd == "commit-msg":
        sys.exit(cmd_commit_msg(args.file))
    if args.cmd == "added":
        sys.exit(cmd_added(args.base))
    if args.cmd == "full":
        sys.exit(cmd_full(args.json))
    sys.exit(cmd_links())


if __name__ == "__main__":
    main()
