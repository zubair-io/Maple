import plistlib
import unittest

import bundle


class InfoPlistTests(unittest.TestCase):
    def setUp(self):
        self.info = bundle.info_plist("1.2.3")

    def test_it_has_its_own_identity_beside_the_store_app(self):
        self.assertEqual(self.info["CFBundleIdentifier"], "app.justmaple.maplesyrup")
        self.assertNotEqual(self.info["CFBundleIdentifier"], "app.justmaple.aperture")
        self.assertEqual(self.info["CFBundleExecutable"], "maple-desktop")
        self.assertEqual(self.info["CFBundleShortVersionString"], "1.2.3")

    def test_finder_offers_it_for_photos_without_taking_the_default(self):
        photos, folders = self.info["CFBundleDocumentTypes"]
        self.assertEqual(photos["LSHandlerRank"], "Alternate")
        self.assertIn("public.camera-raw-image", photos["LSItemContentTypes"])
        self.assertIn("public.jpeg", photos["LSItemContentTypes"])
        self.assertEqual(folders["LSItemContentTypes"], ["public.folder"])
        self.assertEqual(folders["LSHandlerRank"], "Alternate")

    def test_it_serialises_as_a_property_list(self):
        self.assertEqual(plistlib.loads(plistlib.dumps(self.info)), self.info)

    def test_the_version_comes_from_the_crate(self):
        self.assertRegex(bundle.version(), r"^\d+\.\d+\.\d+")

    def test_every_icon_slot_has_a_source_in_the_store_apps_icon_set(self):
        for source in bundle.ICONSET.values():
            self.assertTrue((bundle.ICONS / source).is_file(), source)


if __name__ == "__main__":
    unittest.main()
