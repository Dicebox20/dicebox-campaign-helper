"""Verify a pinned, internally generated NSIS candidate without executing it.

The operator supplies the trusted installer, loose binary and previously verified
extractor pins. This is not an untrusted-archive sandbox or install acceptance.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path, PureWindowsPath
import shutil
import subprocess
import sys

DCH = "dicebox-campaign-helper-desktop.exe"
NODE = "node.exe"
LICENSE = "THIRD_PARTY_NOTICES/node-v24.18.0-LICENSE.txt"
NODE_SHA = "9a4eb5f1c29c6a2e93852ead46b999e284a6a5ca8bab4d4e241d587d025a52de"
LICENSE_SHA = "148eacf7863ef4329224a29398623077200a27194aa075569faf4a0a85566ca5"
UNK = b"__TAURI_BUNDLE_TYPE_VAR_UNK"
NSS = b"__TAURI_BUNDLE_TYPE_VAR_NSS"
EXPECTED = frozenset({
    DCH, NODE, LICENSE, "$PLUGINSDIR/System.dll", "$PLUGINSDIR/modern-wizard.bmp",
    "$PLUGINSDIR/nsDialogs.dll", "$PLUGINSDIR/nsis_tauri_utils.dll",
    "$PLUGINSDIR/StartMenu.dll", "$PLUGINSDIR/NSISdl.dll",
})
LIMIT = 512 * 1024 * 1024


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def sha_file(path):
    h = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def no_reparse(path):
    st = path.lstat()
    require(not path.is_symlink() and not (getattr(st, "st_file_attributes", 0) & 0x400),
            f"Reparse point not allowed: {path}")


def validate_pin(path, pin):
    require(path.is_absolute() and path.is_file(), f"Expected absolute file: {path}")
    no_reparse(path)
    require(len(pin) == 64 and all(c in "0123456789abcdef" for c in pin),
            "Expected lowercase SHA-256")
    require(sha_file(path) == pin, f"Hash mismatch: {path.name}")


def archive_members(text):
    sections = text.split("----------", 1)
    require(len(sections) == 2 and "Type = Nsis" in sections[0], "Expected NSIS listing")
    members = []
    for line in sections[1].splitlines():
        if not line.startswith("Path = "):
            continue
        value = line[7:]
        p = PureWindowsPath(value)
        require(not p.is_absolute() and not p.drive and
                not any(x in ("", ".", "..") or ":" in x for x in value.replace("\\", "/").split("/")),
                "Unsafe archive path")
        members.append(value.replace("\\", "/"))
    require(len(members) == len(EXPECTED) and set(members) == EXPECTED,
            "Unexpected or duplicate NSIS member: review packaging contract")
    return members


def desktop_transform(loose, packaged):
    require(len(loose) == len(packaged), "Desktop size differs")
    if loose.count(UNK) == 1 and loose.replace(UNK, NSS, 1) == packaged:
        return {"kind": "tauri-unk-to-nss", "changedBytes": 3,
                "offset": loose.index(UNK) + len(UNK) - 3}
    if UNK not in loose and NSS in loose and loose == packaged:
        return {"kind": "already-nsis-marked-identical", "changedBytes": 0}
    raise ValueError("Unexpected desktop byte difference or bundle marker")


def emit(path, obj):
    with path.open("x", encoding="utf-8") as stream:
        json.dump(obj, stream, indent=2)
        stream.write("\n")
        stream.flush()
        os.fsync(stream.fileno())


def verify(args):
    require(os.name == "nt", "This verifier requires Windows")
    installer, loose, extractor, output = map(Path, (args.installer, args.loose, args.extractor, args.output))
    dll = extractor.with_name("7z.dll")
    for p, pin in ((installer, args.installer_sha), (loose, args.loose_sha),
                   (extractor, args.extractor_sha), (dll, args.extractor_dll_sha)):
        validate_pin(p, pin)
    require(installer.stat().st_size <= LIMIT and loose.stat().st_size <= LIMIT, "Candidate exceeds size limit")
    require(output.is_absolute() and not output.exists() and output.parent.is_dir(),
            "Use an absolute fresh output directory under an existing owned parent")
    for p in [output.parent, *output.parent.parents]:
        no_reparse(p)
    output.mkdir()
    extracted = output / "extracted"
    manifest = None
    error = None
    try:
        def command(name, *flags):
            result = subprocess.run([str(extractor), *flags], cwd=output,
                                    capture_output=True, timeout=60, check=False)
            (output / (name + ".log")).write_bytes(result.stdout + result.stderr)
            require(result.returncode == 0, f"{name} failed; see retained log")
            return result.stdout.decode("utf-8", errors="strict")

        archive_members(command("archive-list", "l", "-slt", "-sccUTF-8", "-tNsis", "--", str(installer)))
        extracted.mkdir()
        command("extract", "x", "-y", "-sccUTF-8", "-tNsis", "-o" + str(extracted), "--", str(installer))
        files = {}
        for p in extracted.rglob("*"):
            no_reparse(p)
            if p.is_file():
                require(p.stat().st_size <= LIMIT, "Extracted member exceeds size limit")
                files[p.relative_to(extracted).as_posix()] = {"bytes": p.stat().st_size, "sha256": sha_file(p)}
        require(set(files) == EXPECTED and sum(v["bytes"] for v in files.values()) <= LIMIT,
                "Extracted member set or size differs")
        require(files[NODE]["sha256"] == NODE_SHA and files[LICENSE]["sha256"] == LICENSE_SHA,
                "Pinned Node or license differs")
        transform = desktop_transform(loose.read_bytes(), (extracted / DCH).read_bytes())
        manifest = {"status": "ACTUAL_PAYLOAD_VERIFIED_NOT_INSTALLED", "installerSha256": args.installer_sha,
                    "looseExecutableSha256": args.loose_sha, "packagedExecutableSha256": files[DCH]["sha256"],
                    "desktopTransform": transform, "files": files, "extractorSha256": args.extractor_sha,
                    "extractorDllSha256": args.extractor_dll_sha, "installerExecuted": False,
                    "payloadExecuted": False, "installed": False, "runtimeAccepted": False}
    except Exception as exc:
        error = exc
    finally:
        if extracted.exists():
            # Do not follow an unexpected junction during cleanup.
            no_reparse(extracted)
            for p in extracted.rglob("*"):
                no_reparse(p)
            shutil.rmtree(extracted)
    require(not extracted.exists(), "Temporary extraction not removed")
    if error is not None:
        emit(output / "failure.json", {"status": "BLOCKED", "reason": str(error),
                                       "extractedTemporaryFilesRemoved": True})
        raise error
    for p, pin in ((installer, args.installer_sha), (loose, args.loose_sha),
                   (extractor, args.extractor_sha), (dll, args.extractor_dll_sha)):
        validate_pin(p, pin)
    require(manifest is not None, "No verification result")
    manifest["extractedTemporaryFilesRemoved"] = True
    emit(output / "payload-manifest.json", manifest)
    print(json.dumps({"status": manifest["status"], "manifest": str(output / "payload-manifest.json"),
                      "packagedExecutableSha256": manifest["packagedExecutableSha256"],
                      "desktopTransform": manifest["desktopTransform"], "fileCount": len(manifest["files"])}))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ("installer", "installer-sha", "loose", "loose-sha", "extractor",
                 "extractor-sha", "extractor-dll-sha", "output"):
        p.add_argument("--" + name, required=True)
    p.add_argument("--trusted-internal-candidate", action="store_true", required=True,
                   help="Explicitly attest that input and extractor pins were established independently")
    try:
        verify(p.parse_args())
        return 0
    except Exception as exc:
        print(json.dumps({"status": "BLOCKED", "reason": str(exc)}), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
