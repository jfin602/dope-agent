"""Build a deterministic offline installer from the pinned C1 manifest and release binary."""

import argparse
import gzip
import hashlib
import io
import json
import pathlib
import tarfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
MANIFEST = ROOT / "docs/tasks/c-managed-tts/release-manifest.json"


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stage", type=pathlib.Path, required=True)
    parser.add_argument("--binary", type=pathlib.Path, default=ROOT / "target/release/dope-agent")
    parser.add_argument("--output", type=pathlib.Path, required=True)
    args = parser.parse_args()
    manifest = json.loads(MANIFEST.read_text())
    files = {}
    for entry in manifest["files"]:
        relative = pathlib.PurePosixPath(entry["path"])
        if relative.is_absolute() or ".." in relative.parts:
            raise ValueError(f"Unsafe manifest path: {relative}")
        path = args.stage / relative
        if not path.is_file() or path.is_symlink():
            raise ValueError(f"Missing or linked manifest asset: {relative}")
        if path.stat().st_size != entry["bytes"] or digest(path) != entry["sha256"]:
            raise ValueError(f"C1 hash or size mismatch: {relative}")
        files[f"payload/{relative}"] = path
    if not args.binary.is_file() or args.binary.is_symlink():
        raise ValueError("Release binary missing")
    files["payload/bin/dope-agent"] = args.binary
    for name in ("dope-agent.desktop", "dope-agent.service"):
        files[f"payload/integration/{name}"] = ROOT / "packaging" / name

    checksums = "".join(
        f"{digest(path)}  {name.removeprefix('payload/')}\n"
        for name, path in sorted(files.items())
    ).encode()
    version = "0.1.0-" + hashlib.sha256(checksums).hexdigest()[:12]
    added = {
        "VERSION": version.encode() + b"\n",
        "CHECKSUMS": checksums,
        "payload/CHECKSUMS": checksums,
        "install.sh": (ROOT / "packaging/install.sh").read_bytes(),
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with args.output.open("wb") as raw:
        with gzip.GzipFile(filename="", mode="wb", fileobj=raw, mtime=0, compresslevel=6) as zipped:
            with tarfile.open(fileobj=zipped, mode="w") as archive:
                directories = {str(pathlib.PurePosixPath(name).parent) for name in [*files, *added]}
                directories |= {str(parent) for directory in list(directories)
                                for parent in pathlib.PurePosixPath(directory).parents if str(parent) != "."}
                for directory in sorted(directories, key=lambda value: (value.count("/"), value)):
                    info = tarfile.TarInfo(directory + "/")
                    info.type = tarfile.DIRTYPE
                    info.mode = 0o755
                    archive.addfile(info)
                for name in sorted([*files, *added]):
                    if name in added:
                        data = added[name]
                        info = tarfile.TarInfo(name)
                        info.size = len(data)
                        info.mode = 0o755 if name == "install.sh" else 0o644
                        archive.addfile(info, io.BytesIO(data))
                    else:
                        path = files[name]
                        info = tarfile.TarInfo(name)
                        info.size = path.stat().st_size
                        info.mode = 0o755 if name.startswith("payload/bin/") else 0o644
                        with path.open("rb") as source:
                            archive.addfile(info, source)
    print(f"{args.output}: {args.output.stat().st_size} bytes, version {version}, {len(files)} payload files")


if __name__ == "__main__":
    main()
