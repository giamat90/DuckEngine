"""Fetches a planet map, checks it, converts it and writes its credits (card 9-180).

Dev-time only: the engine and the game never import or run this. One command per step:

    python tools/imagery/imagery.py pin   --source moon   # download, print the SHA-256, keep nothing
    python tools/imagery/imagery.py fetch --source moon   # download into the git-ignored folder
    python tools/imagery/imagery.py build --source moon   # fetch, convert, dtex, credits

The sources are listed in `sources.json`. A source whose `sha256` is `null` is not fetched: the
hash is recorded after a person has looked at the file (`pin` prints it), so a changed file is
refused later. Only `https` and the hosts in `ALLOWED_HOSTS` are used, after redirects too, and a
download is cut at the size the manifest states. Pillow is used only to read and shrink the image
(`pillow_loader`); the rest is the standard library. The result is a `dtex` made by
`tools_assetc`, which the game loads when it is there and does without when it is not.

Nothing here is downloaded by a test: the downloader, the loader and the runner are arguments.
"""

import argparse
import hashlib
import http.client
import json
import os
import re
import subprocess
import sys
import tempfile
import time
import urllib.parse
import urllib.request
from dataclasses import dataclass
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
MANIFEST = Path(__file__).with_name("sources.json")
#: The hosts a map may come from. A manifest edit cannot add one: this list is code under review.
ALLOWED_HOSTS = {"svs.gsfc.nasa.gov", "assets.science.nasa.gov"}
#: The largest side of a map, texels (the render port's limit, card 9-28).
MAX_SIDE = 4096
CACHE = REPO / "assets-cache" / "imagery"
OUT = REPO / "assets-cache" / "maps"
CHUNK = 1 << 16
TIMEOUT_SECONDS = 60
#: The whole of one download, however slowly the bytes come.
DEADLINE_SECONDS = 900
#: Seconds a converter step may run.
STEP_SECONDS = 1800
#: The most pixels Pillow will open: four times a 4096 by 4096 picture.
MAX_PIXELS = 4 * MAX_SIDE * MAX_SIDE
RESERVED = {"con", "prn", "aux", "nul", *(f"com{n}" for n in range(1, 10)), *(f"lpt{n}" for n in range(1, 10))}
SHA256 = re.compile(r"^[0-9a-f]{64}$")
NAME = re.compile(r"^[a-z][a-z0-9_]{0,31}$")
FILENAME = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$")


class ImageryError(Exception):
    """Something the script refuses or cannot do; the message says what."""


@dataclass(frozen=True)
class Source:
    name: str
    url: str
    filename: str
    sha256: "str | None"
    max_bytes: int
    credit: str
    output: str


@dataclass(frozen=True)
class Built:
    dtex: Path
    downloaded: bool


def _host_ok(url):
    parts = urllib.parse.urlsplit(url)
    return parts.scheme == "https" and parts.hostname in ALLOWED_HOSTS and not parts.username


def _filename_ok(filename):
    stem = filename.split(".")[0].lower()
    return bool(FILENAME.match(filename)) and ".." not in filename and not filename.endswith(".") and stem not in RESERVED


def parse_source(data):
    """A `Source` from one manifest entry, or an `ImageryError`."""
    try:
        name, url, filename = data["name"], data["url"], data["filename"]
        sha256, max_bytes = data["sha256"], data["max_bytes"]
        credit, output = data["credit"], data["output"]
    except (KeyError, TypeError) as error:
        raise ImageryError(f"a source lacks a field: {error}") from error
    checks = [
        (isinstance(name, str) and NAME.match(name), "name"),
        (isinstance(url, str) and _host_ok(url), "url (https and an allowed host only)"),
        (isinstance(filename, str) and _filename_ok(filename), "filename"),
        (sha256 is None or (isinstance(sha256, str) and SHA256.match(sha256)), "sha256"),
        (isinstance(max_bytes, int) and not isinstance(max_bytes, bool) and max_bytes > 0, "max_bytes"),
        (isinstance(credit, str) and credit.strip(), "credit"),
        (isinstance(output, str) and NAME.match(output), "output"),
    ]
    for ok, field in checks:
        if not ok:
            raise ImageryError(f"source field refused: {field}")
    return Source(name, url, filename, sha256, max_bytes, credit, output)


def load_manifest(path):
    """The sources of the manifest at `path`."""
    try:
        data = json.loads(Path(path).read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        raise ImageryError(f"cannot read the manifest: {error}") from error
    if not isinstance(data, list):
        raise ImageryError("the manifest is a list of sources")
    return [parse_source(item) for item in data]


def sha256_file(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(CHUNK), b""):
            digest.update(chunk)
    return digest.hexdigest()


class GuardedRedirect(urllib.request.HTTPRedirectHandler):
    """Follows a redirect only to https on an allowed host: the request is never sent elsewhere."""

    def redirect_request(self, req, fp, code, msg, headers, newurl):
        if not _host_ok(newurl):
            raise ImageryError(f"redirected to a host that is not allowed: {newurl}")
        return super().redirect_request(req, fp, code, msg, headers, newurl)


def default_opener(url, timeout=None):
    """`urlopen` with the guarded redirect."""
    return urllib.request.build_opener(GuardedRedirect).open(url, timeout=timeout)


def _download(source, directory, opener, clock=time.monotonic):
    """Downloads into a temporary file in `directory`; returns its path and SHA-256."""
    fd, name = tempfile.mkstemp(dir=directory, prefix=".part-")
    temp = Path(name)
    digest, total, deadline = hashlib.sha256(), 0, clock() + DEADLINE_SECONDS
    try:
        with os.fdopen(fd, "wb") as out, opener(source.url, timeout=TIMEOUT_SECONDS) as response:
            if not _host_ok(response.geturl()):
                raise ImageryError(f"redirected to a host that is not allowed: {response.geturl()}")
            for chunk in iter(lambda: response.read(CHUNK), b""):
                total += len(chunk)
                if total > source.max_bytes:
                    raise ImageryError(f"more than the {source.max_bytes} bytes the manifest allows")
                if clock() > deadline:
                    raise ImageryError(f"the download took more than {DEADLINE_SECONDS} seconds")
                digest.update(chunk)
                out.write(chunk)
    except (OSError, http.client.HTTPException) as error:
        temp.unlink(missing_ok=True)
        raise ImageryError(f"the download failed: {error}") from error
    except BaseException:
        temp.unlink(missing_ok=True)
        raise
    return temp, digest.hexdigest()


def fetch(source, cache_dir, opener=default_opener, clock=time.monotonic):
    """The path of the verified file and whether it was downloaded now."""
    if source.sha256 is None:
        raise ImageryError(f"{source.name}: no SHA-256 is recorded; look at the file with `pin` first")
    cache_dir.mkdir(parents=True, exist_ok=True)
    dest = cache_dir / source.filename
    if dest.is_symlink():
        raise ImageryError(f"{dest} is a symbolic link; remove it")
    if dest.is_file() and sha256_file(dest) == source.sha256:
        return dest, False
    temp, got = _download(source, cache_dir, opener, clock)
    if got != source.sha256:
        temp.unlink(missing_ok=True)
        raise ImageryError(f"{source.name}: the SHA-256 is {got}, not the recorded {source.sha256}")
    temp.replace(dest)
    return dest, True


def pin(source, cache_dir, opener=default_opener, clock=time.monotonic):
    """Downloads once, keeps nothing and returns the SHA-256 for a person to record."""
    cache_dir.mkdir(parents=True, exist_ok=True)
    temp, got = _download(source, cache_dir, opener, clock)
    temp.unlink(missing_ok=True)
    return got


def downscale_size(width, height, max_side):
    """The size of a picture shrunk to at most `max_side` on its longer side, never enlarged."""
    longest = max(width, height)
    if longest <= max_side:
        return width, height
    return max(1, width * max_side // longest), max(1, height * max_side // longest)


def write_ppm(path, width, height, rgb):
    with open(path, "wb") as out:
        out.write(f"P6\n{width} {height}\n255\n".encode("ascii"))
        out.write(rgb)


def convert(src, out_ppm, loader, max_side=MAX_SIDE):
    """Reads `src` with `loader` and writes a binary PPM; refuses a picture that does not fit."""
    width, height, rgb = loader(src, max_side)
    if not (0 < width <= max_side and 0 < height <= max_side):
        raise ImageryError(f"the picture is {width} by {height}, outside 1..{max_side}")
    if len(rgb) != width * height * 3:
        raise ImageryError("the loader returned the wrong number of bytes")
    write_ppm(out_ppm, width, height, rgb)


def pillow_loader(path, max_side):
    """Reads an image with Pillow and shrinks it; returns (width, height, RGB bytes)."""
    try:
        import warnings

        from PIL import Image  # dev-time only, listed in THIRD_PARTY.md
    except ImportError as error:
        raise ImageryError("Pillow is needed: pip install Pillow") from error
    Image.MAX_IMAGE_PIXELS = MAX_PIXELS
    try:
        with warnings.catch_warnings():
            # A picture over the limit is an error here, not a warning.
            warnings.simplefilter("error", Image.DecompressionBombWarning)
            with Image.open(path) as image:
                if image.mode not in ("RGB", "RGBA", "L", "P"):
                    raise ImageryError(f"the image mode {image.mode} is not supported (use an 8-bit file)")
                size = downscale_size(image.width, image.height, max_side)
                if image.mode != "RGB":
                    image = image.convert("RGB")
                if size != image.size:
                    image = image.resize(size, Image.LANCZOS)
                return size[0], size[1], image.tobytes()
    except (OSError, ValueError, SyntaxError, Image.DecompressionBombError, Image.DecompressionBombWarning) as error:
        raise ImageryError(f"cannot read the image: {error}") from error


def run_command(command):
    """The exit code of `command`; 127 when it cannot be started, 124 when it runs too long."""
    try:
        return subprocess.call(command, cwd=REPO, timeout=STEP_SECONDS)
    except subprocess.TimeoutExpired:
        return 124
    except OSError:
        return 127


def make_dtex(ppm, dtex, runner=run_command):
    """Asks `tools_assetc` for an sRGB dtex of `ppm`."""
    partial = dtex.with_name(dtex.name + ".part")
    command = ["cargo", "run", "-q", "--release", "-p", "tools_assetc", "--", "--srgb", str(ppm), str(partial)]
    code = runner(command)
    if code != 0:
        partial.unlink(missing_ok=True)
        raise ImageryError(f"tools_assetc failed (exit code {code})")
    partial.replace(dtex)


def credits_text(sources):
    lines = [
        "Planet map credits",
        "",
        "These maps are not committed to the repository: they are downloaded by",
        "tools/imagery/imagery.py and used only on the machine that ran it.",
        "",
    ]
    for source in sources:
        lines.append(f"{source.name}: {source.credit}")
        lines.append(f"  source: {source.url}")
    lines += [
        "",
        "NASA acknowledged as the source of its images. The use of these images is not endorsed",
        "by NASA, and no NASA logo is used.",
        "",
    ]
    return "\n".join(lines)


def build(source, cache_dir, out_dir, *, opener=default_opener, loader=pillow_loader, runner=run_command):
    """Fetches, converts, makes the dtex and writes the credits; the PPM is not kept."""
    path, downloaded = fetch(source, cache_dir, opener)
    out_dir.mkdir(parents=True, exist_ok=True)
    dtex = out_dir / f"{source.output}.dtex"
    with tempfile.TemporaryDirectory(dir=cache_dir) as scratch:
        ppm = Path(scratch) / f"{source.output}.ppm"
        convert(path, ppm, loader)
        make_dtex(ppm, dtex, runner)
    (out_dir / f"CREDITS-{source.output}.txt").write_text(credits_text([source]), encoding="utf-8")
    return Built(dtex, downloaded)


def main(argv=None, *, opener=default_opener, loader=pillow_loader, runner=run_command, manifest=MANIFEST):
    parser = argparse.ArgumentParser(prog="imagery", description=__doc__.split("\n")[0])
    parser.add_argument("command", choices=["pin", "fetch", "build"])
    parser.add_argument("--source", default="moon")
    parser.add_argument("--cache", type=Path, default=CACHE)
    parser.add_argument("--out", type=Path, default=OUT)
    try:
        args = parser.parse_args(argv)
    except SystemExit as exit_:
        return 2 if exit_.code else 0
    try:
        sources = {s.name: s for s in load_manifest(manifest)}
        if args.source not in sources:
            print(f"error: unknown source {args.source}; known: {', '.join(sorted(sources))}", file=sys.stderr)
            return 2
        source = sources[args.source]
        if args.command == "pin":
            print(f'"sha256": "{pin(source, args.cache, opener)}"')
        elif args.command == "fetch":
            path, downloaded = fetch(source, args.cache, opener)
            print(f"{'downloaded' if downloaded else 'already there'}: {path}")
        else:
            built = build(source, args.cache, args.out, opener=opener, loader=loader, runner=runner)
            print(f"{'downloaded and ' if built.downloaded else ''}built {built.dtex}")
    except ImageryError as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
