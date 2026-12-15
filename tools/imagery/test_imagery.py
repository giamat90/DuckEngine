"""Tests for the imagery script (card 9-180).

The script fetches a planet map into a git-ignored folder, checks its SHA-256, converts it to a PPM
of at most 4096 texels, makes a dtex with `tools_assetc` and writes a credits file. Nothing here
touches the network, Pillow or cargo: the downloader, the image loader and the runner are injected.
"""

import contextlib
import hashlib
import io
import json
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import imagery

GOOD = b"not really a tiff, but the bytes the hash is of"
GOOD_SHA = hashlib.sha256(GOOD).hexdigest()
URL = "https://svs.gsfc.nasa.gov/vis/a000000/a004700/a004720/lroc_color_poles_4k.tif"


def entry(**over):
    base = {
        "name": "moon",
        "url": URL,
        "filename": "lroc_color_poles_4k.tif",
        "sha256": GOOD_SHA,
        "max_bytes": 1000,
        "credit": "NASA's Scientific Visualization Studio",
        "output": "moon",
    }
    base.update(over)
    return base


def source(**over):
    return imagery.parse_source(entry(**over))


class FakeResponse(io.BytesIO):
    def __init__(self, data, final_url=URL):
        super().__init__(data)
        self.final_url = final_url

    def geturl(self):
        return self.final_url

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        return False


class FakeOpener:
    def __init__(self, data=GOOD, final_url=URL):
        self.data, self.final_url, self.calls = data, final_url, []

    def __call__(self, url, timeout=None):
        self.calls.append(url)
        return FakeResponse(self.data, self.final_url)


def tiny_loader(width=4, height=2):
    def load(path, max_side):
        return width, height, bytes(range(width * height * 3))
    return load


class Runner:
    """Stands for tools_assetc: it writes its output file (the last argument) when it succeeds."""

    def __init__(self, code=0):
        self.code, self.calls = code, []

    def __call__(self, command):
        self.calls.append(command)
        if self.code == 0:
            Path(command[-1]).write_bytes(b"dtex")
        return self.code


class ManifestTests(unittest.TestCase):
    def test_a_good_entry_parses(self):
        s = source()
        self.assertEqual((s.name, s.filename, s.sha256), ("moon", "lroc_color_poles_4k.tif", GOOD_SHA))

    def test_a_missing_hash_is_allowed_before_it_is_pinned(self):
        self.assertIsNone(source(sha256=None).sha256)

    def test_the_nasa_science_assets_host_is_allowed_and_a_lookalike_is_not(self):
        url = "https://assets.science.nasa.gov/content/dam/science/esd/eo/images/bmng/x.jpg"
        self.assertEqual(source(url=url, filename="x.jpg").url, url)
        with self.assertRaises(imagery.ImageryError):
            source(url="https://assets.science.nasa.gov.evil.example/x.jpg", filename="x.jpg")

    def test_refusals(self):
        bad = [
            {"url": URL.replace("https", "http")},
            {"url": "https://example.com/x.tif"},
            {"url": "https://svs.gsfc.nasa.gov.evil.example/x.tif"},
            {"filename": "../x.tif"},
            {"filename": "a/b.tif"},
            {"filename": ""},
            {"filename": "CON.tif"},
            {"filename": "map."},
            {"sha256": "abc"},
            {"sha256": "Z" * 64},
            {"max_bytes": 0},
            {"max_bytes": "big"},
            {"credit": ""},
            {"name": "Moon Map"},
        ]
        for change in bad:
            with self.subTest(change=change), self.assertRaises(imagery.ImageryError):
                source(**change)

    def test_a_missing_field_is_refused(self):
        data = entry()
        del data["credit"]
        with self.assertRaises(imagery.ImageryError):
            imagery.parse_source(data)

    def test_the_shipped_manifest_is_valid_and_names_the_moon(self):
        sources = imagery.load_manifest(imagery.MANIFEST)
        self.assertIn("moon", [s.name for s in sources])

    def test_a_manifest_that_is_not_a_list_is_refused(self):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "m.json"
            path.write_text(json.dumps({"sources": 1}))
            with self.assertRaises(imagery.ImageryError):
                imagery.load_manifest(path)
            path.write_text("{not json")
            with self.assertRaises(imagery.ImageryError):
                imagery.load_manifest(path)


class HashTests(unittest.TestCase):
    def test_sha256_of_a_file(self):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "f"
            path.write_bytes(b"abc")
            self.assertEqual(
                imagery.sha256_file(path),
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            )


class FetchTests(unittest.TestCase):
    def test_it_downloads_and_checks_the_hash(self):
        with tempfile.TemporaryDirectory() as d:
            opener = FakeOpener()
            path, downloaded = imagery.fetch(source(), Path(d), opener)
            self.assertTrue(downloaded)
            self.assertEqual(path.read_bytes(), GOOD)
            self.assertEqual(opener.calls, [URL])

    def test_a_second_run_downloads_nothing(self):
        with tempfile.TemporaryDirectory() as d:
            imagery.fetch(source(), Path(d), FakeOpener())
            opener = FakeOpener()
            path, downloaded = imagery.fetch(source(), Path(d), opener)
            self.assertFalse(downloaded)
            self.assertEqual(opener.calls, [])
            self.assertTrue(path.exists())

    def test_a_different_hash_is_refused_and_leaves_nothing(self):
        with tempfile.TemporaryDirectory() as d:
            with self.assertRaises(imagery.ImageryError):
                imagery.fetch(source(), Path(d), FakeOpener(data=b"changed"))
            self.assertEqual(list(Path(d).iterdir()), [])

    def test_a_download_over_the_size_limit_is_refused_and_leaves_nothing(self):
        with tempfile.TemporaryDirectory() as d:
            with self.assertRaises(imagery.ImageryError):
                imagery.fetch(source(max_bytes=10), Path(d), FakeOpener())
            self.assertEqual(list(Path(d).iterdir()), [])

    def test_a_redirect_to_another_host_is_refused(self):
        with tempfile.TemporaryDirectory() as d:
            opener = FakeOpener(final_url="https://example.com/x.tif")
            with self.assertRaises(imagery.ImageryError):
                imagery.fetch(source(), Path(d), opener)
            self.assertEqual(list(Path(d).iterdir()), [])

    def test_an_unpinned_source_is_not_fetched_without_the_pin_command(self):
        with tempfile.TemporaryDirectory() as d:
            opener = FakeOpener()
            with self.assertRaises(imagery.ImageryError):
                imagery.fetch(source(sha256=None), Path(d), opener)
            self.assertEqual(opener.calls, [])

    def test_pinning_reports_the_hash_and_keeps_no_file(self):
        with tempfile.TemporaryDirectory() as d:
            self.assertEqual(imagery.pin(source(sha256=None), Path(d), FakeOpener()), GOOD_SHA)
            self.assertEqual(list(Path(d).iterdir()), [])

    def test_a_stale_file_with_the_wrong_hash_is_replaced_by_a_good_download(self):
        with tempfile.TemporaryDirectory() as d:
            (Path(d) / "lroc_color_poles_4k.tif").write_bytes(b"stale")
            opener = FakeOpener()
            path, downloaded = imagery.fetch(source(), Path(d), opener)
            self.assertTrue(downloaded)
            self.assertEqual(path.read_bytes(), GOOD)


class NetworkTests(unittest.TestCase):
    def test_a_network_error_is_an_imagery_error(self):
        def broken(url, timeout=None):
            raise OSError("no route")
        with tempfile.TemporaryDirectory() as d:
            with self.assertRaises(imagery.ImageryError):
                imagery.fetch(source(), Path(d), broken)
            self.assertEqual(list(Path(d).iterdir()), [])

    def test_a_read_that_fails_half_way_leaves_nothing(self):
        class Half(FakeResponse):
            def read(self, n=-1):
                if self.tell() > 0:
                    raise OSError("connection reset")
                return super().read(5)
        with tempfile.TemporaryDirectory() as d:
            with self.assertRaises(imagery.ImageryError):
                imagery.fetch(source(), Path(d), lambda url, timeout=None: Half(GOOD))
            self.assertEqual(list(Path(d).iterdir()), [])

    def test_the_size_limit_is_exact(self):
        with tempfile.TemporaryDirectory() as d:
            exact = source(max_bytes=len(GOOD))
            imagery.fetch(exact, Path(d), FakeOpener())
        with tempfile.TemporaryDirectory() as d:
            with self.assertRaises(imagery.ImageryError):
                imagery.fetch(source(max_bytes=len(GOOD) - 1), Path(d), FakeOpener())

    def test_a_download_that_takes_too_long_is_refused(self):
        ticks = iter([0, imagery.DEADLINE_SECONDS + 1])
        with tempfile.TemporaryDirectory() as d:
            with self.assertRaises(imagery.ImageryError):
                imagery.fetch(source(), Path(d), FakeOpener(), clock=lambda: next(ticks))
            self.assertEqual(list(Path(d).iterdir()), [])

    def test_the_timeout_is_passed_to_the_opener(self):
        seen = []
        def opener(url, timeout=None):
            seen.append(timeout)
            return FakeResponse(GOOD)
        with tempfile.TemporaryDirectory() as d:
            imagery.fetch(source(), Path(d), opener)
        self.assertEqual(seen, [imagery.TIMEOUT_SECONDS])

    def test_the_real_redirect_handler_refuses_another_host_before_any_request(self):
        handler = imagery.GuardedRedirect()
        request = imagery.urllib.request.Request(URL)
        for url in ["https://example.com/x.tif", "http://svs.gsfc.nasa.gov/x.tif", "https://user@svs.gsfc.nasa.gov/x.tif"]:
            with self.subTest(url=url), self.assertRaises(imagery.ImageryError):
                handler.redirect_request(request, None, 302, "Found", {}, url)
        good = handler.redirect_request(
            request, None, 302, "Found", {}, "https://svs.gsfc.nasa.gov/other/x.tif")
        self.assertEqual(good.full_url, "https://svs.gsfc.nasa.gov/other/x.tif")

    def test_the_default_opener_is_the_guarded_one(self):
        self.assertTrue(issubclass(imagery.GuardedRedirect, imagery.urllib.request.HTTPRedirectHandler))
        self.assertIs(imagery.fetch.__defaults__[0], imagery.default_opener)

    def test_a_symbolic_link_in_the_cache_is_refused(self):
        # A real link needs a privilege on some systems, so the check is driven through the call.
        with tempfile.TemporaryDirectory() as d:
            with mock.patch.object(Path, "is_symlink", return_value=True):
                with self.assertRaises(imagery.ImageryError):
                    imagery.fetch(source(), Path(d), FakeOpener())


class PillowTests(unittest.TestCase):
    def test_a_missing_pillow_is_a_clear_error(self):
        saved = imagery.sys.modules.get("PIL", "absent")
        imagery.sys.modules["PIL"] = None  # makes `import PIL` raise ImportError
        try:
            with self.assertRaises(imagery.ImageryError) as caught:
                imagery.pillow_loader(Path("x.tif"), 4096)
        finally:
            if saved == "absent":
                del imagery.sys.modules["PIL"]
            else:
                imagery.sys.modules["PIL"] = saved
        self.assertIn("Pillow", str(caught.exception))


class ConvertTests(unittest.TestCase):
    def test_downscale_keeps_the_ratio_and_never_enlarges(self):
        self.assertEqual(imagery.downscale_size(8192, 4096, 4096), (4096, 2048))
        self.assertEqual(imagery.downscale_size(27360, 13680, 4096), (4096, 2048))
        self.assertEqual(imagery.downscale_size(3000, 1500, 4096), (3000, 1500))
        self.assertEqual(imagery.downscale_size(9600, 3240, 4096), (4096, 1382))
        self.assertEqual(imagery.downscale_size(1, 1, 4096), (1, 1))
        self.assertEqual(imagery.downscale_size(100000, 1, 4096), (4096, 1))
        self.assertEqual(imagery.downscale_size(4096, 4096, 4096), (4096, 4096))
        self.assertEqual(imagery.downscale_size(4097, 2, 4096), (4096, 1))

    def test_a_ppm_has_the_header_and_the_bytes(self):
        with tempfile.TemporaryDirectory() as d:
            out = Path(d) / "m.ppm"
            imagery.convert(Path("in.tif"), out, tiny_loader(4, 2))
            data = out.read_bytes()
            self.assertTrue(data.startswith(b"P6\n4 2\n255\n"))
            self.assertEqual(data[len(b"P6\n4 2\n255\n"):], bytes(range(24)))

    def test_a_loader_that_returns_the_wrong_byte_count_is_refused(self):
        with tempfile.TemporaryDirectory() as d:
            def bad(path, side):
                return 4, 2, b"\0" * 5
            with self.assertRaises(imagery.ImageryError):
                imagery.convert(Path("in.tif"), Path(d) / "m.ppm", bad)
            self.assertFalse((Path(d) / "m.ppm").exists())

    def test_a_loader_that_returns_too_large_a_picture_is_refused(self):
        with tempfile.TemporaryDirectory() as d:
            def big(path, side):
                return 5000, 1, b"\0" * 15000
            with self.assertRaises(imagery.ImageryError):
                imagery.convert(Path("in.tif"), Path(d) / "m.ppm", big)

    def test_a_loader_with_a_zero_side_is_refused(self):
        with tempfile.TemporaryDirectory() as d:
            with self.assertRaises(imagery.ImageryError):
                imagery.convert(Path("in.tif"), Path(d) / "m.ppm", lambda p, s: (0, 2, b""))


class DtexAndCreditsTests(unittest.TestCase):
    def test_the_runner_is_asked_for_an_srgb_dtex(self):
        runner = Runner()
        with tempfile.TemporaryDirectory() as d:
            dtex = Path(d) / "a.dtex"
            imagery.make_dtex(Path("a.ppm"), dtex, runner)
            (command,) = runner.calls
            self.assertIn("tools_assetc", command)
            self.assertIn("--srgb", command)
            self.assertEqual(command[-2], "a.ppm")
            # The tool writes a temporary name, renamed when it succeeded: no half file is left.
            self.assertEqual(dtex.read_bytes(), b"dtex")
            self.assertEqual([p.name for p in Path(d).iterdir()], ["a.dtex"])

    def test_a_runner_that_fails_is_an_error(self):
        with tempfile.TemporaryDirectory() as d:
            def half(command):
                Path(command[-1]).write_bytes(b"half")
                return 1
            with self.assertRaises(imagery.ImageryError):
                imagery.make_dtex(Path("a.ppm"), Path(d) / "a.dtex", half)
            self.assertEqual(list(Path(d).iterdir()), [])

    def test_a_command_that_cannot_start_is_an_exit_code_not_a_traceback(self):
        self.assertEqual(imagery.run_command(["definitely-not-a-program-9-180"]), 127)

    def test_the_credits_name_the_credit_the_source_and_the_no_endorsement_rule(self):
        text = imagery.credits_text([source()])
        self.assertIn("NASA's Scientific Visualization Studio", text)
        self.assertIn(URL, text)
        self.assertIn("not endorsed", text.lower())
        self.assertIn("no nasa logo is used", text.lower())


class BuildTests(unittest.TestCase):
    def build(self, d, opener, runner=None):
        runner = runner or Runner()
        return imagery.build(
            source(), Path(d) / "cache", Path(d) / "out",
            opener=opener, loader=tiny_loader(), runner=runner,
        ), runner

    def test_a_build_makes_the_ppm_the_dtex_command_and_the_credits(self):
        with tempfile.TemporaryDirectory() as d:
            result, runner = self.build(d, FakeOpener())
            self.assertTrue(result.downloaded)
            self.assertEqual(len(runner.calls), 1)
            self.assertEqual(result.dtex, Path(d) / "out" / "moon.dtex")
            credits = (Path(d) / "out" / "CREDITS-moon.txt").read_text()
            self.assertIn("NASA's Scientific Visualization Studio", credits)
            # The PPM is a means, not a result: it is not left in the output folder or the cache.
            self.assertEqual(
                sorted(p.name for p in (Path(d) / "out").iterdir()), ["CREDITS-moon.txt", "moon.dtex"]
            )
            self.assertEqual([p.name for p in (Path(d) / "cache").iterdir()], ["lroc_color_poles_4k.tif"])

    def test_two_sources_keep_their_own_credits(self):
        with tempfile.TemporaryDirectory() as d:
            other = imagery.parse_source(entry(name="mars", output="mars", credit="USGS Astrogeology"))
            imagery.build(source(), Path(d) / "c", Path(d) / "o", opener=FakeOpener(),
                          loader=tiny_loader(), runner=Runner())
            imagery.build(other, Path(d) / "c", Path(d) / "o", opener=FakeOpener(),
                          loader=tiny_loader(), runner=Runner())
            self.assertIn("NASA", (Path(d) / "o" / "CREDITS-moon.txt").read_text())
            self.assertIn("USGS Astrogeology", (Path(d) / "o" / "CREDITS-mars.txt").read_text())

    def test_a_second_build_downloads_nothing(self):
        with tempfile.TemporaryDirectory() as d:
            self.build(d, FakeOpener())
            opener = FakeOpener()
            result, _ = self.build(d, opener)
            self.assertFalse(result.downloaded)
            self.assertEqual(opener.calls, [])

    def test_a_failing_dtex_step_is_an_error(self):
        with tempfile.TemporaryDirectory() as d:
            with self.assertRaises(imagery.ImageryError):
                self.build(d, FakeOpener(), Runner(code=2))


class CommandLineTests(unittest.TestCase):
    def run_main(self, argv, **deps):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = imagery.main(argv, **deps)
        return code, out.getvalue(), err.getvalue()

    def manifest(self, d, sha=GOOD_SHA):
        path = Path(d) / "m.json"
        path.write_text(json.dumps([entry(sha256=sha)]))
        return path

    def test_an_unknown_source_is_a_usage_error(self):
        code, _, err = self.run_main(["fetch", "--source", "pluto"])
        self.assertEqual(code, 2)
        self.assertIn("unknown source", err)

    def test_no_command_is_a_usage_error_and_help_is_not(self):
        self.assertEqual(self.run_main([])[0], 2)
        self.assertEqual(self.run_main(["--help"])[0], 0)

    def test_pin_prints_the_hash_to_record(self):
        with tempfile.TemporaryDirectory() as d:
            code, out, _ = self.run_main(
                ["pin", "--cache", str(Path(d) / "c")], opener=FakeOpener(), manifest=self.manifest(d, None)
            )
            self.assertEqual((code, out.strip()), (0, f'"sha256": "{GOOD_SHA}"'))

    def test_fetch_then_build_from_the_command_line(self):
        with tempfile.TemporaryDirectory() as d:
            common = dict(opener=FakeOpener(), manifest=self.manifest(d), loader=tiny_loader(), runner=Runner())
            args = ["--cache", str(Path(d) / "c"), "--out", str(Path(d) / "o")]
            code, out, _ = self.run_main(["fetch", *args], **common)
            self.assertEqual(code, 0)
            self.assertIn("downloaded", out)
            code, out, _ = self.run_main(["build", *args], **common)
            self.assertEqual(code, 0)
            self.assertIn("built", out)
            self.assertTrue((Path(d) / "o" / "moon.dtex").is_file())

    def test_a_refusal_is_exit_code_one_with_a_message_and_no_traceback(self):
        with tempfile.TemporaryDirectory() as d:
            code, _, err = self.run_main(
                ["fetch", "--cache", str(Path(d) / "c")],
                opener=FakeOpener(data=b"changed"), manifest=self.manifest(d),
            )
            self.assertEqual(code, 1)
            self.assertIn("error:", err)


if __name__ == "__main__":
    unittest.main()
