#!/usr/bin/env python3
"""Build an isolated literal-input variant of the reference Qwen Code release."""

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import tempfile


VERSION = "0.28.4-alt-ai-literal.2"
CHUNK = Path("lib/chunks/chunk-ZAUIGOGA.js")
SOURCE_HASH = "d15fe8bf20c5ee7946610d110eb42a446630dbd3b68cb62d01231a4e42a83f8d"
LAUNCHER_HASH = "1461b5ef9149b86e58ea22ddb9cc0616679437f9ff0011cf7c3c102f94568abf"
ORIGINAL = b"let initialPartList=extractPartsFromUserMessage(options.userMessage);"
LITERAL = (
    b'let initialPartList=process.env.QWEN_ALT_AI_LITERAL_INPUT==="1"?'
    b"[{text:input}]:extractPartsFromUserMessage(options.userMessage);"
)
HEADLESS_ENTRY = b"return promptIdContext.run(prompt_id,async()=>{let adapter;"
REASONING_IMPORT = b'''import {
    applyReasoningSelection,
    clearReasoningRequestOverrides,
    getConfiguredModelReasoning,
    getGptReasoningOverrideState,
    isReasoningSelectionSupported,
    parseReasoningSelection
} from "./chunk-RZHZV5B2.js";
'''
REASONING_OVERRIDE = b'''return promptIdContext.run(prompt_id,async()=>{
    const requestedEffort = process.env.QWEN_ALT_AI_REASONING_EFFORT;
    if (process.env.QWEN_ALT_AI_LITERAL_INPUT === "1" && requestedEffort) {
        const selection = parseReasoningSelection(requestedEffort);
        const generation = config.getContentGeneratorConfig();
        const model = generation?.model;
        const reasoning = getConfiguredModelReasoning(config);
        if (!generation || !selection || selection === "default" ||
            !isReasoningSelectionSupported(model, selection, generation.thinkingMandatory, reasoning) ||
            (selection !== "none" && getGptReasoningOverrideState(generation, reasoning)?.blocksTierChange)) {
            throw new Error("Requested reasoning effort is unavailable for the selected model");
        }
        clearReasoningRequestOverrides(generation, config);
        applyReasoningSelection(config, selection);
    }
    let adapter;'''
LAUNCHER = Path("bin/qwen")
BUILD_RECORD = Path("alt-ai-build.json")
EXEC = b'QWEN_CODE_LAUNCHER_PATH="$ROOT/bin/qwen" exec '


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def build(source, output):
    manifest = json.loads((source / "manifest.json").read_text())
    if (manifest.get("version"), manifest.get("target")) != ("0.28.4", "darwin-arm64"):
        raise ValueError("expected the Qwen Code 0.28.4 darwin-arm64 distribution")
    chunk = (source / CHUNK).read_bytes()
    if (sha256(chunk) != SOURCE_HASH or chunk.count(ORIGINAL) != 1
            or chunk.count(HEADLESS_ENTRY) != 1):
        raise ValueError("Qwen headless bundle differs from the reviewed source")
    launcher = (source / LAUNCHER).read_bytes()
    if sha256(launcher) != LAUNCHER_HASH or launcher.count(EXEC) != 1:
        raise ValueError("Qwen launcher differs from the reviewed layout")
    if output.exists() or output.is_symlink():
        raise ValueError("choose a new output directory")
    if output.is_relative_to(source):
        raise ValueError("build outside the source distribution")

    patched_chunk = REASONING_IMPORT + chunk.replace(ORIGINAL, LITERAL, 1).replace(
        HEADLESS_ENTRY, REASONING_OVERRIDE, 1
    )
    chunk_hash = sha256(patched_chunk)
    launcher_check = f'''if [ "${{QWEN_ALT_AI_LITERAL_INPUT:-}}" = 1 ] || {{ [ "$#" -eq 1 ] && [ "$1" = --version ]; }}; then
    digest="$(/usr/bin/shasum -a 256 "$ROOT/{CHUNK}")"
    if [ "${{digest%% *}}" != "{chunk_hash}" ]; then
        printf '%s\\n' 'Qwen literal-input bundle does not match its build' >&2
        exit 1
    fi
fi
if [ "$#" -eq 1 ] && [ "$1" = --version ]; then
    printf '%s\\n' '{VERSION}'
    exit 0
fi
'''.encode()
    patched_launcher = launcher.replace(EXEC, launcher_check + EXEC, 1)
    with tempfile.TemporaryDirectory(prefix="qwen-literal-", dir=output.parent) as staging:
        staged = Path(staging) / "distribution"
        shutil.copytree(source, staged, symlinks=True)
        # Check the private copy before writing. A preserved link in a parent
        # directory can redirect a patch just as a linked file can.
        for relative in (CHUNK, LAUNCHER, BUILD_RECORD):
            path = staged
            for part in relative.parts:
                path /= part
                if path.is_symlink():
                    raise ValueError(f"symlink in Qwen build destination: {relative}")
        (staged / CHUNK).write_bytes(patched_chunk)
        (staged / LAUNCHER).write_bytes(patched_launcher)
        record = {
            "version": VERSION,
            "base_version": manifest["version"],
            "target": manifest["target"],
            "base_chunk_sha256": SOURCE_HASH,
            "literal_chunk_sha256": chunk_hash,
            "launcher_sha256": sha256(patched_launcher),
        }
        (staged / BUILD_RECORD).write_text(json.dumps(record, indent=2) + "\n")
        staged.rename(output)
    print(json.dumps(record, indent=2))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        output = args.output.parent.resolve(strict=True) / args.output.name
        build(args.source.resolve(strict=True), output)
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
