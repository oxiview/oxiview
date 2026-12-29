#!/usr/bin/env python3
"""PreToolUse gate for oxiview commands that require prior owner confirmation.

AGENTS.md requires human confirmation before snapshot acceptance, performance
baseline recording, full benchmark runs, and native measurement or probe
windows. This hook turns that prose rule into a deterministic prompt:

- Antigravity: ``force_ask`` (always prompts, ignoring cached grants); every
  other command gets an explicit ``allow`` because Antigravity treats an empty
  response as a denial.
- Claude Code: ``permissionDecision: ask`` (interactive prompt).
- Codex CLI: exit 2 with a reason. After the owner confirms in chat, prefix the
  command with ``OXIVIEW_CONFIRMED=1``.

Window-free commands (numbered ``bench --m2``..``--m11`` scopes without
``--record``, ordinary ``verify``, ``--headless`` / ``--render`` example runs)
pass through untouched. The example list is read from ``examples/`` at run time
so new demo applications are gated without editing this file.

Usage: ``confirm_gates.py --harness antigravity|claude|codex`` (payload on
stdin) or ``confirm_gates.py --self-test``.
"""

from __future__ import annotations

import json
import os
import re
import shlex
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
BYPASS = "OXIVIEW_CONFIRMED"
SEGMENT_SPLIT = re.compile(r"&&|\|\||[;|\n]")
ENV_ASSIGNMENT = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*=")
WINDOW_FREE_BENCH = re.compile(r"^--m([2-9]|1[01])$")
WINDOW_FREE_APP_ARGS = {"--headless", "--help", "-h", "--render", "--version"}


def example_packages() -> set[str]:
    examples = REPO_ROOT / "examples"
    if not examples.is_dir():
        return set()
    return {entry.name for entry in examples.iterdir() if (entry / "Cargo.toml").is_file()}


def tokenize(segment: str) -> list[str]:
    try:
        return shlex.split(segment, posix=True)
    except ValueError:
        return segment.split()


def strip_env(tokens: list[str]) -> tuple[dict[str, str], list[str]]:
    env: dict[str, str] = {}
    index = 0
    while index < len(tokens) and ENV_ASSIGNMENT.match(tokens[index]):
        key, _, value = tokens[index].partition("=")
        env[key] = value
        index += 1
    if index < len(tokens) and tokens[index] == "env":
        return strip_env(tokens[index + 1 :])
    return env, tokens[index:]


def xtask_gate(args: list[str]) -> str | None:
    if any(arg in ("--help", "-h") for arg in args):
        return None
    positional = [arg for arg in args if not arg.startswith("-")]
    if not positional or positional[0] == "help":
        return None
    subcommand = positional[0]
    if positional[:2] == ["web", "smoke"]:
        return "the WebGPU smoke opens a foreground browser window"
    if subcommand == "snapshot" and "--accept" in args:
        return "`snapshot --accept` updates pixel baselines and requires prior human confirmation"
    if subcommand == "verify" and "--full" in args:
        return "`verify --full` runs the full benchmark suite with native measurement windows"
    if subcommand == "bench":
        if "--record" in args:
            return "`bench --record` rewrites performance baselines and requires prior human confirmation"
        if "--m10-fullscreen" in args:
            return "native M10 fullscreen latency measurement opens a window on the owner's desktop"
        if "--m7-native" in args or "--m7-hitches" in args:
            return "native M7 scroll measurement opens a window on the owner's desktop"
        if not any(WINDOW_FREE_BENCH.match(arg) for arg in args):
            return "a full `bench` run opens native measurement windows"
    return None


def cargo_run_gate(args: list[str], examples: set[str]) -> str | None:
    if "--" in args:
        split = args.index("--")
        cargo_args, app_args = args[:split], args[split + 1 :]
    else:
        cargo_args, app_args = args, []
    package = None
    example = None
    for index, arg in enumerate(cargo_args):
        following = cargo_args[index + 1] if index + 1 < len(cargo_args) else None
        if arg in ("-p", "--package"):
            package = following
        elif arg.startswith("--package="):
            package = arg.split("=", 1)[1]
        elif arg == "--example":
            example = following
        elif arg.startswith("--example="):
            example = arg.split("=", 1)[1]
    if package == "oxiview-setup" and not set(app_args).intersection(WINDOW_FREE_APP_ARGS | {"--verify", "--silent", "--recover"}):
        return "the native installer opens a window on the owner's desktop"
    if package == "oxiview-bundler" and app_args[:2] == ["installer", "preview"]:
        return "the installer preview opens a native window"
    native_example = example is not None and "probe" in example
    if not native_example and package not in examples:
        return None
    if any(arg in WINDOW_FREE_APP_ARGS for arg in app_args):
        return None
    target = example if native_example else package
    return f"`{target}` without `--headless` opens a native window on the owner's desktop"


def gate_reason(command: str) -> tuple[str | None, bool]:
    """Return the first gate reason and whether the segment carries the bypass."""
    examples = example_packages()
    for segment in SEGMENT_SPLIT.split(command):
        env, tokens = strip_env(tokenize(segment.strip()))
        if len(tokens) < 2 or Path(tokens[0]).name != "cargo":
            continue
        if tokens[1] == "xtask":
            reason = xtask_gate(tokens[2:])
        elif tokens[1:4] == ["oxiview", "installer", "preview"]:
            reason = "the installer preview opens a native window"
        elif tokens[1] == "run":
            reason = cargo_run_gate(tokens[2:], examples)
        else:
            reason = None
        if reason:
            return reason, env.get(BYPASS) == "1"
    return None, False


def extract_command(payload: dict) -> str:
    tool_call = payload.get("toolCall")
    if isinstance(tool_call, dict):
        args = tool_call.get("args") or {}
        return str(args.get("CommandLine") or "")
    tool_input = payload.get("tool_input")
    if isinstance(tool_input, dict):
        return str(tool_input.get("command") or tool_input.get("cmd") or "")
    return ""


def respond(harness: str, payload: dict) -> int:
    reason, bypass = gate_reason(extract_command(payload))
    if reason is None:
        if harness == "antigravity":
            # Antigravity requires an explicit decision; an empty object is
            # parsed as a denial. The global guard already answers "allow".
            print(json.dumps({"decision": "allow"}))
        return 0
    message = (
        f"oxiview confirmation gate: {reason} (AGENTS.md hard rules). "
        "State the workload and expected duration, then wait for the owner to confirm."
    )
    if harness == "antigravity":
        print(json.dumps({"decision": "force_ask", "reason": message}))
        return 0
    if harness == "claude":
        print(
            json.dumps(
                {
                    "hookSpecificOutput": {
                        "hookEventName": "PreToolUse",
                        "permissionDecision": "ask",
                        "permissionDecisionReason": message,
                    }
                }
            )
        )
        return 0
    if bypass or os.environ.get(BYPASS) == "1":
        return 0
    sys.stderr.write(
        message + f" After the owner confirms in chat, rerun with `{BYPASS}=1 <command>`.\n"
    )
    return 2


SELF_TEST_CASES = {
    "cargo xtask verify": False,
    "cargo xtask verify --full": True,
    "cargo xtask bench --m10-fullscreen": True,
    "cargo xtask bench --m10-fullscreen --record": True,
    "cargo xtask web smoke --release": True,
    "cargo xtask web verify": False,
    "cargo run --release -p compositing-lab -- --headless": False,
    "cargo run --release -p compositing-lab -- --native-smoke": True,
    "cargo run --release -p oxiview-ui-design -- --headless": False,
    "cargo run --release -p oxiview-ui-design -- --native-smoke": True,
    "cargo run --release -p devtools-lab -- --headless": False,
    "cargo run --release -p devtools-lab --features hot-patch -- --headless": False,
    "cargo run --release -p devtools-lab -- --render": False,
    "cargo run --release -p devtools-lab -- --render target/xtask/devtools-lab-render": False,
    "cargo run --release -p devtools-lab -- --help": False,
    "cargo run --release -p devtools-lab -- --native-smoke": True,
    "cargo run -p devtools-lab": True,
    "cargo run -p window-lab -- --headless": False,
    "cargo run -p oxiview-setup -- --headless": False,
    "cargo run -p oxiview-setup -- --preview welcome": True,
    "cargo run -p oxiview-bundler -- installer preview": True,
    "cargo oxiview installer preview --scenario success": True,
    "cargo oxiview installer test": False,
    "cargo run --release -p window-lab -- --native-smoke": True,
    "cargo run --release -p compositing-lab -- --fullscreen-latency --json": True,
    "cargo run --release -p compositing-lab -- --help": False,
    "cargo xtask bench --m10": False,
    "cargo xtask bench --m10 --record": True,
    "cargo xtask bench --m11": False,
    "cargo xtask bench --m11 --record": True,
    "cargo xtask --json bench --m4": False,
    "cargo xtask bench --m4 --record": True,
    "cargo xtask bench": True,
    "cargo xtask bench --m7-native": True,
    "cargo xtask help bench": False,
    "cargo xtask bench --help": False,
    "cargo xtask snapshot --review": False,
    "cargo xtask snapshot --accept all": True,
    "cd /repo && cargo xtask test -p oxiview-core": False,
    "cargo fmt && cargo xtask snapshot --accept oxiview-widgets/button": True,
    "cargo run --release -p motion-lab -- --headless": False,
    "cargo run --release -p motion-lab -- --native-smoke": True,
    "cargo run -p widget-gallery -- --render examples/widget-gallery/.artifacts": False,
    "cargo run --release -p oxiview-platform-macos --features diagnostics --example m9_desktop_probe -- --run": True,
    "cargo run --release -p oxiview-platform-macos --features diagnostics --example m10_compositing_probe -- --run": True,
    "cargo run --release -p oxiview-platform-macos --features diagnostics --example m10_compositing_probe -- --help": False,
    "cargo run -p xtask -- verify": False,
    "RUST_LOG=debug cargo run -p desktop-workbench": True,
    "echo 'cargo xtask bench --record'": False,
}


def self_test() -> int:
    examples = example_packages()
    if "motion-lab" not in examples:
        sys.stderr.write(f"self-test expects examples/motion-lab under {REPO_ROOT}\n")
        return 1
    failures = [
        command
        for command, gated in SELF_TEST_CASES.items()
        if (gate_reason(command)[0] is not None) != gated
    ]
    _, bypass = gate_reason("OXIVIEW_CONFIRMED=1 cargo xtask bench --record")
    if not bypass:
        failures.append("bypass prefix not detected")
    for failure in failures:
        sys.stderr.write(f"FAIL: {failure}\n")
    print(f"{len(SELF_TEST_CASES) + 1 - len(failures)}/{len(SELF_TEST_CASES) + 1} cases passed")
    return 1 if failures else 0


def main() -> int:
    argv = sys.argv[1:]
    if argv == ["--self-test"]:
        return self_test()
    if len(argv) != 2 or argv[0] != "--harness" or argv[1] not in ("antigravity", "claude", "codex"):
        sys.stderr.write("usage: confirm_gates.py --harness antigravity|claude|codex | --self-test\n")
        return 0
    raw = sys.stdin.read()
    try:
        payload = json.loads(raw) if raw.strip() else {}
    except json.JSONDecodeError:
        payload = {}
    if not isinstance(payload, dict):
        payload = {}
    return respond(argv[1], payload)


if __name__ == "__main__":
    sys.exit(main())
