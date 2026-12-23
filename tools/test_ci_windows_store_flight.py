"""Exercise beta-only discovery and creation against simulated HTTPS and CLI responses."""

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import MagicMock, call, patch
from urllib.parse import parse_qs

import windows_store_flight as store

PRODUCT = "9P1D8BCHZR93"
GROUP = "1152921504606962205"
NAME = "Maple Windows Beta"
ID = "43e448df-97c9-4a43-a0bc-2a445e736bcd"
OTHER = "671c2857-725e-4faf-9e9e-ea1191ef879c"
APP = {"Id": PRODUCT, "LastPublishedApplicationSubmission": {"Id": "123"}}
CREATED = {"FlightId": ID, "FriendlyName": NAME, "GroupIds": [GROUP]}
BETA = {"flightId": ID, "friendlyName": NAME, "groupIds": [GROUP]}
UNRELATED = {"flightId": OTHER, "friendlyName": "Other", "groupIds": ["333"]}
EMPTY = {"value": [], "totalCount": 0}
TOKEN = (200, {"access_token": "example-token"})


def connection(status, payload):
    conn = MagicMock()
    response = conn.getresponse.return_value.__enter__.return_value
    response.status = status
    response.read.return_value = json.dumps(payload).encode()
    return conn


class FlightTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.output = Path(directory.name) / "output"
        self.env = {
            "GITHUB_EVENT_NAME": "push",
            "GITHUB_REF": "refs/heads/main",
            "PRODUCT_ID": PRODUCT,
            "BETA_GROUP_ID": GROUP,
            "TENANT_ID": ID,
            "CLIENT_ID": OTHER,
            "CLIENT_SECRET": "example+secret&/",
            "GITHUB_OUTPUT": str(self.output),
        }
        self.https = self.enterContext(patch.object(store, "HTTPSConnection"))
        self.cli = self.enterContext(patch.object(subprocess, "run"))

    def invoke(self, *responses, app=APP, created=CREATED, **changes):
        self.https.reset_mock()
        self.cli.reset_mock()
        connections = [connection(*response) for response in responses]
        self.https.side_effect = connections
        self.cli.side_effect = [
            subprocess.CompletedProcess([], 0, stdout=json.dumps(data).encode())
            for data in (app, created)
        ]
        self.output.unlink(missing_ok=True)
        with patch.dict(os.environ, self.env | changes):
            store.main()
        self.assertEqual(self.output.read_text(), f"flight_id={ID}\n")
        return connections

    def blocked(self, *responses, **changes):
        with self.assertRaises((RuntimeError, ValueError, TypeError)) as raised:
            self.invoke(*responses, **changes)
        self.assertNotIn("example-token", str(raised.exception))
        self.assertNotIn("example+secret", str(raised.exception))
        self.assertFalse(self.output.exists() and self.output.read_text())
        self.assertLessEqual(self.cli.call_count, 1)

    def test_only_configured_main_after_first_publication(self):
        for changes in (
            {"GITHUB_EVENT_NAME": "workflow_dispatch"},
            {"GITHUB_REF": "refs/tags/v0.1.6"},
            {"PRODUCT_ID": "9WZDNCRD91MD"},
            {"BETA_GROUP_ID": "--help"},
            {"CLIENT_SECRET": ""},
            {"CLIENT_ID": ""},
            {"TENANT_ID": "../other"},
            {"app": {**APP, "LastPublishedApplicationSubmission": None}},
            {"app": {**APP, "Id": "other"}},
        ):
            with self.subTest(changes=changes):
                self.blocked(**changes)
                self.https.assert_not_called()

    def test_create_only_on_empty_flight_list_or_documented_first_404(self):
        for empty in ((200, EMPTY), (404, None)):
            with self.subTest(empty=empty):
                auth, listing = self.invoke(TOKEN, empty)
                self.assertEqual(
                    self.https.call_args_list,
                    [
                        call("login.microsoftonline.com", timeout=30),
                        call("manage.devcenter.microsoft.com", timeout=30),
                    ],
                )
                self.assertEqual(
                    auth.request.call_args.args, ("POST", f"/{ID}/oauth2/token")
                )
                body = parse_qs(auth.request.call_args.kwargs["body"])
                self.assertEqual(body["client_secret"], [self.env["CLIENT_SECRET"]])
                self.assertEqual(
                    body["resource"], ["https://manage.devcenter.microsoft.com"]
                )
                self.assertEqual(
                    listing.request.call_args.kwargs["headers"],
                    {"Authorization": "Bearer example-token"},
                )
                self.assertEqual(
                    [c.args[0] for c in self.cli.call_args_list],
                    [
                        ["msstore", "apps", "get", PRODUCT],
                        [
                            "msstore",
                            "flights",
                            "create",
                            PRODUCT,
                            NAME,
                            "--group-ids",
                            GROUP,
                        ],
                    ],
                )

    def test_reuse_unique_exact_match_on_later_page_with_fixed_host(self):
        first = {
            "value": [UNRELATED],
            "totalCount": 2,
            "@nextLink": "//example.invalid",
        }
        last = {"value": [BETA], "totalCount": 2}
        _, page1, page2 = self.invoke(TOKEN, (200, first), (200, last))
        self.cli.assert_called_once()
        for skip, page in enumerate([page1, page2]):
            self.assertEqual(self.https.call_args_list[1 + skip].args[0], store.STORE)
            path = f"/v1.0/my/applications/{PRODUCT}/listflights?skip={skip}&top=100"
            self.assertEqual(page.request.call_args.args, ("GET", path))

    def test_reject_ambiguous_unrelated_or_malformed_flights(self):
        for rows in (
            [UNRELATED],
            [BETA, BETA],
            [BETA, {**UNRELATED, "groupIds": [GROUP]}],
            [BETA, {**UNRELATED, "friendlyName": NAME.lower()}],
            [{**BETA, "groupIds": [GROUP, "333"]}],
            [{**BETA, "flightId": ID + "\nfoo=bar"}],
            [None],
        ):
            with self.subTest(rows=rows):
                self.blocked(TOKEN, (200, {"value": rows, "totalCount": len(rows)}))

    def test_fail_closed_on_redirect_auth_failure_or_incomplete_pagination(self):
        partial = (200, {"value": [BETA], "totalCount": 2})
        for responses in (
            ((404, {}),),
            ((302, {}),),
            ((200, {}),),
            (TOKEN, (307, {})),
            (TOKEN, (403, {"message": "example-token example+secret"})),
            (TOKEN, (200, {})),
            (TOKEN, (200, {**EMPTY, "@nextLink": "unexpected"})),
            (TOKEN, (200, {**EMPTY, "totalCount": 1})),
            (TOKEN, partial, (404, {})),
            (TOKEN, partial, (200, EMPTY)),
        ):
            with self.subTest(responses=responses):
                self.blocked(*responses)

    def test_unexpected_create_response_never_sets_output(self):
        for change in (
            {"FlightId": None},
            {"FlightId": "00000000-0000-0000-0000-000000000000"},
            {"FriendlyName": "Other"},
            {"GroupIds": [GROUP, "333"]},
        ):
            with self.subTest(change=change), self.assertRaises(ValueError):
                self.invoke(TOKEN, (200, EMPTY), created=CREATED | change)
            self.assertEqual(self.output.read_text(), "")


if __name__ == "__main__":
    unittest.main()
