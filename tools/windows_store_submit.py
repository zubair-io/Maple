"""Submit a Store bundle on a main push (flight only) or stable tag push."""

import argparse
import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path
from uuid import UUID

MAPLE_PRODUCT = "9P1D8BCHZR93"
FLIGHT_NAME = "Maple Windows Beta"
WAIT_SECONDS = 120 * 60
POLL_SECONDS = 60
IN_PROGRESS = {
    "CommitStarted",
    "PreProcessing",
    "Certification",
    "PendingPublication",
    "Publishing",
    "Release",
    "Published",  # The flight may briefly still point to a completed submission.
}


def guid(value):
    try:
        parsed = UUID(value) if isinstance(value, str) else None
    except ValueError:
        parsed = None
    if not parsed or not parsed.int or str(parsed) != value.lower():
        raise ValueError("Expected a nonempty, canonical Microsoft identifier")
    return str(parsed)


def require_group():
    group = os.environ.get("BETA_GROUP_ID", "")
    if not re.fullmatch(r"[0-9]+", group):
        raise ValueError("Main builds require a numeric beta tester group ID")
    return group


def destination():
    ref = os.environ.get("GITHUB_REF", "")
    if os.environ.get("GITHUB_EVENT_NAME") != "push":
        raise ValueError("Store submissions require a push event")
    product = os.environ.get("PRODUCT_ID", "")
    if product != MAPLE_PRODUCT:
        raise ValueError("Expected Maple's Store product ID")
    if ref == "refs/heads/main":
        require_group()
        flight = os.environ.get("BETA_FLIGHT_ID", "")
        if not flight:
            raise ValueError("Main builds require BETA_FLIGHT_ID")
    elif re.fullmatch(r"refs/tags/v[0-9]+\.[0-9]+\.[0-9]+", ref):
        flight = os.environ.get("FLIGHT_ID", "")
    else:
        raise ValueError("Store submissions require main or a stable version tag")
    return product, guid(flight) if flight else ""


def lookup(*args):
    # msstore v0.4.5 writes PascalCase JSON to stdout and progress to stderr.
    # Submission JSON can include a signed upload URL. Never log it.
    result = subprocess.run(
        ["msstore", *args], check=True, stdout=subprocess.PIPE, timeout=60
    )
    try:
        data = json.loads(result.stdout)
    except ValueError:
        raise ValueError("Invalid JSON from msstore") from None
    if not isinstance(data, dict) or not data:
        raise ValueError("Expected a nonempty object from msstore")
    return data


def has_id(value):
    return isinstance(value, str) and bool(value.strip())


def require_published(product):
    app = lookup("apps", "get", product)
    published = app.get("LastPublishedApplicationSubmission")
    if (
        app.get("Id") != product
        or not isinstance(published, dict)
        or not has_id(published.get("Id"))
    ):
        raise ValueError("Could not verify the product's first published submission")
    return app


def is_untouched_first_draft(target, current):
    # Partner Center opens an empty draft with every new flight, and msstore
    # publish fills that draft instead of deleting it.
    return (
        "LastPublishedFlightSubmission" in target
        and target["LastPublishedFlightSubmission"] is None
        and current.get("Status") == "PendingCommit"
        and current.get("FlightPackages") == []
    )


def wait_for_flight(product, flight):
    # The CLI's "poll" stops after CommitStarted. Wait for Partner Center
    # to clear the pending pointer before allowing publish to replace packages.
    deadline = time.monotonic() + WAIT_SECONDS
    while True:
        target = lookup("flights", "get", product, flight)
        groups = target.get("GroupIds")
        if str(target.get("FlightId")).lower() != flight.lower():
            raise ValueError("Partner Center returned a different flight")
        if not isinstance(groups, list) or not groups or not all(map(has_id, groups)):
            raise ValueError("The flight needs at least one valid tester group")
        if os.environ["GITHUB_REF"] == "refs/heads/main" and (
            target.get("FriendlyName") != FLIGHT_NAME or groups != [require_group()]
        ):
            raise ValueError("The beta flight name or tester group has changed")
        if "PendingFlightSubmission" not in target:
            raise ValueError("Missing flight submission state")
        pending = target["PendingFlightSubmission"]
        if pending is None:
            return
        if not isinstance(pending, dict) or not has_id(pending.get("Id")):
            raise ValueError("Invalid pending flight submission")

        current = lookup("flights", "submission", "get", product, flight)
        if (
            str(current.get("FlightId")).lower() != flight.lower()
            or current.get("Id") != pending["Id"]
        ):
            raise ValueError("Flight submission changed during preflight")
        if is_untouched_first_draft(target, current):
            return
        status = current.get("Status")
        if not isinstance(status, str) or status not in IN_PROGRESS:
            raise ValueError(
                "Flight has a draft, failure or unknown state. Review in Partner Center."
            )
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise ValueError("Timed out waiting for the previous flight submission")
        print(f"Waiting for the previous flight submission ({status})", flush=True)
        time.sleep(min(POLL_SECONDS, remaining))


def submit(dry_run=False):
    product, flight = destination()
    bundles = list(Path("store").glob("*.msixbundle"))
    if len(bundles) != 1 or not bundles[0].is_file() or bundles[0].is_symlink():
        raise ValueError("Expected exactly one regular MSIX bundle in store/")
    bundle = bundles[0]
    if not bundle.stat().st_size:
        raise ValueError("The Store bundle is empty")
    args = [
        "msstore",
        "publish",
        str(bundle.absolute()),
        "--appId",
        product,
        "--replacePackages",
    ]
    if flight:
        args.extend(["--flightId", flight])
    if dry_run:
        print("Dry run:", subprocess.list2cmdline(args))
        return

    # publish can delete a preexisting draft, even with --noCommit.
    # Check only the destination's pending state. Flights have their own drafts.
    app = require_published(product)
    if flight:
        wait_for_flight(product, flight)
    elif (
        "PendingApplicationSubmission" not in app
        or app["PendingApplicationSubmission"] is not None
    ):
        raise ValueError(
            "Product submission is pending or unknown. Review in Partner Center."
        )
    subprocess.run(args, check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Check local routing without contacting the Store",
    )
    try:
        submit(parser.parse_args().dry_run)
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        sys.exit(f"Store submission stopped: {error}")
