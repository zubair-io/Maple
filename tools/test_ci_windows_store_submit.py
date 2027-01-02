"""Exercise the Windows release routing and msstore v0.4.5 JSON contract offline."""

import io
import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import windows_store_submit as store

PRODUCT = "9P1D8BCHZR93"
BETA = "43e448df-97c9-4a43-a0bc-2a445e736bcd"
OTHER = "671c2857-725e-4faf-9e9e-ea1191ef879c"
TAG = "refs/tags/v1.2.3"
APP = {
    "Id": PRODUCT,
    "LastPublishedApplicationSubmission": {"Id": "101"},
    "PendingApplicationSubmission": None,
}
FLIGHT = {
    "FlightId": BETA,
    "FriendlyName": "Maple Windows Beta",
    "GroupIds": ["0"],
    "PendingFlightSubmission": None,
}
BUSY = {**FLIGHT, "PendingFlightSubmission": {"Id": "102"}}
ACTIVE = {"FlightId": BETA, "Id": "102", "Status": "Certification"}
NEW = {**BUSY, "LastPublishedFlightSubmission": None}
EMPTY_DRAFT = {**ACTIVE, "Status": "PendingCommit", "FlightPackages": []}


class StoreTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.addCleanup(os.chdir, Path.cwd())
        os.chdir(tmp.name)
        Path("store").mkdir()
        self.bundle = Path("store/Maple Windows.msixbundle")
        self.bundle.write_bytes(b"bundle")
        self.publish = [
            "msstore",
            "publish",
            str(self.bundle.absolute()),
            "--appId",
            PRODUCT,
            "--replacePackages",
        ]
        env = patch.dict(
            os.environ,
            {
                "GITHUB_EVENT_NAME": "push",
                "GITHUB_REF": "refs/heads/main",
                "PRODUCT_ID": PRODUCT,
                "BETA_GROUP_ID": "0",
                "BETA_FLIGHT_ID": BETA,
                "FLIGHT_ID": OTHER,
            },
        )
        env.start()
        self.addCleanup(env.stop)
        runner = patch.object(store.subprocess, "run")
        self.run = runner.start()
        self.addCleanup(runner.stop)

    def respond(self, *payloads):
        self.run.reset_mock()
        self.run.side_effect = [
            subprocess.CompletedProcess(
                [],
                0,
                stdout=body if isinstance(body, bytes) else json.dumps(body).encode(),
            )
            for body in (*payloads, None)
        ]

    def commands(self):
        return [call.args[0] for call in self.run.call_args_list]

    def assert_blocked(self):
        with self.assertRaises(ValueError):
            store.submit()
        for command in self.commands():
            self.assertIn("get", command)

    def test_main_can_only_publish_to_its_own_flight(self):
        self.respond(APP, FLIGHT)
        store.submit()
        self.assertEqual(
            self.commands(),
            [
                ["msstore", "apps", "get", PRODUCT],
                ["msstore", "flights", "get", PRODUCT, BETA],
                self.publish + ["--flightId", BETA],
            ],
        )
        for call in self.run.call_args_list:
            self.assertTrue(call.kwargs["check"])

    def test_stable_tag_uses_only_its_optional_flight(self):
        os.environ["GITHUB_REF"] = TAG
        self.respond(APP, {**FLIGHT, "FlightId": OTHER})
        store.submit()
        self.assertEqual(self.commands()[-1], self.publish + ["--flightId", OTHER])
        del os.environ["FLIGHT_ID"]
        self.respond(APP)
        store.submit()
        self.assertEqual(
            self.commands(), [["msstore", "apps", "get", PRODUCT], self.publish]
        )

    def test_invalid_configuration_never_falls_back(self):
        for changes in (
            {"GITHUB_EVENT_NAME": "workflow_dispatch"},
            {"GITHUB_EVENT_NAME": "pull_request"},
            {"GITHUB_REF": "refs/heads/testing"},
            {"GITHUB_REF": TAG + "-rc1"},
            {"PRODUCT_ID": "9WZDNCRD91MD"},
            {"PRODUCT_ID": ""},
            {"BETA_FLIGHT_ID": ""},
            {"BETA_GROUP_ID": ""},
            {"BETA_GROUP_ID": "0,1"},
            {"BETA_FLIGHT_ID": "  "},
            {"BETA_FLIGHT_ID": "--appId"},
            {"BETA_FLIGHT_ID": "00000000-0000-0000-0000-000000000000"},
            {"GITHUB_REF": TAG, "FLIGHT_ID": " "},
            {"GITHUB_REF": TAG, "PRODUCT_ID": ""},
            {"GITHUB_REF": TAG, "PRODUCT_ID": "9WZDNCRD91MD"},
        ):
            with self.subTest(changes=changes), patch.dict(os.environ, changes):
                self.assert_blocked()
        del os.environ["BETA_FLIGHT_ID"]
        self.assert_blocked()
        self.run.assert_not_called()

    def test_exactly_one_nonempty_bundle(self):
        self.bundle.unlink()
        self.assert_blocked()
        self.bundle.touch()
        self.assert_blocked()
        self.bundle.write_bytes(b"first")
        Path("store/second.msixbundle").write_bytes(b"second")
        self.assert_blocked()
        self.run.assert_not_called()

    def test_dry_run_is_entirely_local(self):
        with patch("sys.stdout", new_callable=io.StringIO) as output:
            store.submit(dry_run=True)
        self.assertIn("--flightId " + BETA, output.getvalue())
        self.run.assert_not_called()

    def test_wrong_or_unpublished_product(self):
        for app in (
            {**APP, "Id": "other"},
            {**APP, "LastPublishedApplicationSubmission": None},
            {},
            [],
        ):
            with self.subTest(app=app):
                self.respond(app)
                self.assert_blocked()

    def test_do_not_replace_product_draft(self):
        os.environ.update(GITHUB_REF=TAG, FLIGHT_ID="")
        for app in (
            {**APP, "PendingApplicationSubmission": {"Id": "102"}},
            {k: v for k, v in APP.items() if k != "PendingApplicationSubmission"},
        ):
            self.respond(app)
            self.assert_blocked()

    def test_incomplete_wrong_or_untargeted_flight(self):
        for flight in (
            b"invalid json",
            [],
            {k: v for k, v in FLIGHT.items() if k != "PendingFlightSubmission"},
            {**FLIGHT, "FlightId": OTHER},
            {**FLIGHT, "FriendlyName": "Another audience"},
            {**FLIGHT, "GroupIds": ["1"]},
            {**FLIGHT, "GroupIds": ["0", "1"]},
            {**FLIGHT, "GroupIds": []},
            {**FLIGHT, "GroupIds": "0"},
            {**FLIGHT, "GroupIds": [""]},
            {**FLIGHT, "PendingFlightSubmission": {}},
        ):
            with self.subTest(flight=flight):
                self.respond(APP, flight)
                self.assert_blocked()

    def test_do_not_replace_draft_failure_or_changed_submission(self):
        for current in (
            {**ACTIVE, "Status": "PendingCommit"},
            {**ACTIVE, "Status": "CertificationFailed"},
            {**ACTIVE, "Status": "unknown"},
            {**ACTIVE, "FlightId": OTHER},
            {**ACTIVE, "Id": "103"},
            {},
        ):
            with self.subTest(current=current):
                self.respond(APP, BUSY, current)
                self.assert_blocked()

    def test_fills_the_empty_draft_of_a_new_flight(self):
        self.respond(APP, NEW, EMPTY_DRAFT)
        store.submit()
        self.assertEqual(self.commands()[-1], self.publish + ["--flightId", BETA])

    def test_only_an_untouched_first_draft_can_be_filled(self):
        for flight, current in (
            (BUSY, EMPTY_DRAFT),
            ({**NEW, "LastPublishedFlightSubmission": {"Id": "101"}}, EMPTY_DRAFT),
            (NEW, {**EMPTY_DRAFT, "FlightPackages": [{"FileName": "a.msixbundle"}]}),
            (NEW, {**EMPTY_DRAFT, "FlightPackages": None}),
            (NEW, {**EMPTY_DRAFT, "Status": "CommitFailed"}),
            (NEW, {**EMPTY_DRAFT, "Id": "103"}),
        ):
            with self.subTest(flight=flight, current=current):
                self.respond(APP, flight, current)
                self.assert_blocked()

    @patch.object(store.time, "sleep")
    def test_waits_for_clear_pending_pointer(self, sleep):
        self.respond(APP, BUSY, ACTIVE, FLIGHT)
        store.submit()
        self.assertEqual(
            self.commands()[2],
            ["msstore", "flights", "submission", "get", PRODUCT, BETA],
        )
        self.assertEqual(self.commands()[3], self.commands()[1])
        self.assertEqual(self.commands()[-1], self.publish + ["--flightId", BETA])
        sleep.assert_called_once()

    @patch.object(store, "WAIT_SECONDS", 0)
    def test_timeout_does_not_publish(self):
        self.respond(APP, BUSY, ACTIVE)
        self.assert_blocked()

    def test_cli_failure_is_terminal(self):
        self.run.side_effect = subprocess.CalledProcessError(1, ["msstore"])
        with self.assertRaises(subprocess.CalledProcessError):
            store.submit()
        self.run.assert_called_once()


if __name__ == "__main__":
    unittest.main()
