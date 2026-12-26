"""Offline protocol/safety regression tests for the Wi-Fi qualification CLI."""

import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import panorama_wifi as wifi


class PanoramaWifiTests(unittest.TestCase):
    def test_raw_slashes_and_untrusted_paths(self):
        self.assertEqual(
            wifi.request_path(1, "DCIM/PANORAMA/001_0123/PANO_0001.DNG"),
            "/v2?storage=1&path=DCIM/PANORAMA/001_0123/PANO_0001.DNG",
        )
        for path in ("DCIM/../secret", "DCIM/a&storage=0", "DCIM/a\r\nX: y"):
            with self.assertRaises(ValueError):
                wifi.request_path(1, path)

    def test_directory_redirect_is_validated_not_followed(self):
        path = "DCIM/PANORAMA/001_0123/"
        valid = f"http://{wifi.HOST}/v2/?storage=1&path={path}"
        self.assertEqual(
            wifi.classify(1, path, 301, {"location": valid}), {"path": path}
        )
        self.assertIsNone(wifi.classify(1, path, 404, {}))
        for location in (
            valid.replace(wifi.HOST, "example.com"),
            valid.replace("storage=1", "storage=0"),
            valid + "&storage=1",
        ):
            with self.assertRaises(RuntimeError):
                wifi.classify(1, path, 301, {"location": location})
        for status in (200, 403, 500):
            with self.assertRaises(RuntimeError):
                wifi.classify(1, path, status, {})

    def test_sources_include_names_beyond_a_gap_and_require_control(self):
        folder = "001_0123"
        expected = [
            f"DCIM/PANORAMA/{folder}/PANO_0002.DNG",
            f"DCIM/PANORAMA/{folder}/PANO_0005.DNG",
        ]
        checked = []

        def scan(storage, label, paths):
            checked.extend(paths)
            return [{"path": path, "bytes": 10} for path in paths if path in expected]

        with (
            patch.object(wifi, "require_control") as control,
            patch.object(wifi, "probe", return_value={"path": folder}),
            patch.object(wifi, "scan", side_effect=scan),
        ):
            result = wifi.sources(1, folder)
        control.assert_called_once_with(1)
        self.assertEqual(len(checked), 9999)
        self.assertTrue(checked[-1].endswith("PANO_9999.DNG"))
        self.assertEqual([item["path"] for item in result["sources"]], expected)
        self.assertEqual(result["expected_bytes"], 20)

    def test_original_header_and_exclusive_destination(self):
        path = "DCIM/PANORAMA/001_0123/PANO_0001.DNG"
        good = {
            "content-length": "28123136",
            "content-type": "application/octet-stream",
        }
        self.assertEqual(wifi.classify(1, path, 200, good)["bytes"], 28123136)
        for headers in (
            {**good, "content-type": "text/html"},
            {**good, "content-length": "0"},
        ):
            with self.assertRaises(RuntimeError):
                wifi.classify(1, path, 200, headers)
        with tempfile.TemporaryDirectory() as directory:
            target = Path(directory) / "original.DNG"
            target.write_bytes(b"existing-original")
            with self.assertRaises(FileExistsError), target.open("xb"):
                self.fail("Exclusive creation must not replace existing originals")
            self.assertEqual(target.read_bytes(), b"existing-original")


if __name__ == "__main__":
    unittest.main()
