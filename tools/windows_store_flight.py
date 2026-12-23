"""Find Maple's private beta flight or create it on the first eligible main push."""

import json
import os
import subprocess
import sys
from contextlib import closing
from http.client import HTTPException, HTTPSConnection
from urllib.parse import urlencode

from windows_store_submit import (
    FLIGHT_NAME,
    MAPLE_PRODUCT,
    guid,
    has_id,
    lookup,
    require_group,
    require_published,
)

STORE = "manage.devcenter.microsoft.com"


def request(host, method, path, headers, body=None, allow_empty=False):
    # HTTPSConnection never follows redirects. Keep credentials on their original
    # hosts and never include response bodies, headers or tokens in diagnostics.
    try:
        with closing(HTTPSConnection(host, timeout=30)) as conn:
            conn.request(method, path, body=body, headers=headers)
            with conn.getresponse() as response:
                if response.status == 404 and allow_empty:
                    return {"value": [], "totalCount": 0}
                if response.status != 200:
                    raise RuntimeError(
                        f"Microsoft {method} failed (HTTP {response.status})"
                    )
                data = json.loads(response.read())
    except (HTTPException, OSError, ValueError) as error:
        raise RuntimeError(
            f"Microsoft {method} failed ({type(error).__name__})"
        ) from None
    if not isinstance(data, dict):
        raise TypeError("Expected a JSON object from Microsoft")
    return data


def access_token(secret):
    tenant = guid(os.environ.get("TENANT_ID"))
    body = urlencode(
        {
            "grant_type": "client_credentials",
            "client_id": guid(os.environ.get("CLIENT_ID")),
            "client_secret": secret,
            "resource": f"https://{STORE}",
        }
    )
    token = request(
        "login.microsoftonline.com",
        "POST",
        f"/{tenant}/oauth2/token",
        {"Content-Type": "application/x-www-form-urlencoded"},
        body,
    ).get("access_token")
    if not has_id(token):
        raise ValueError("Missing Microsoft access token")
    return token


def list_flights(token):
    # msstore v0.4.5 prints a table, stops at 100 flights and reports both
    # empty and failed requests as errors. Only the REST API distinguishes them.
    path = f"/v1.0/my/applications/{MAPLE_PRODUCT}/listflights"
    flights = []
    total = None
    while True:
        # Rebuild the page URL on the Store host instead of following @nextLink.
        # get-flights-for-an-app also documents 404 for a product with no flights.
        page = request(
            STORE,
            "GET",
            f"{path}?skip={len(flights)}&top=100",
            {"Authorization": f"Bearer {token}"},
            allow_empty=not flights,
        )
        rows, count = page.get("value"), page.get("totalCount")
        if (
            not isinstance(rows, list)
            or type(count) is not int
            or (total is not None and total != count)
            or len(flights) + len(rows) > count
            or (not rows and count != 0)
        ):
            raise ValueError("Incomplete or inconsistent Store flight list")
        total = count
        flights.extend(rows)
        if len(flights) == total:
            if page.get("@nextLink"):
                raise ValueError("Store returned an unexpected extra page")
            return flights


def resolve_flight(group, flights):
    if not flights:
        created = lookup(
            "flights", "create", MAPLE_PRODUCT, FLIGHT_NAME, "--group-ids", group
        )
        name, groups = created.get("FriendlyName"), created.get("GroupIds")
        if name != FLIGHT_NAME or groups != [group]:
            raise ValueError(
                "Created flight does not match the requested beta audience"
            )
        return guid(created.get("FlightId"))

    seen = set()
    match = None
    for row in flights:
        if not isinstance(row, dict):
            raise TypeError("Invalid Store flight")
        flight = guid(row.get("flightId"))
        name, groups = row.get("friendlyName"), row.get("groupIds")
        if (
            flight in seen
            or not has_id(name)
            or not isinstance(groups, list)
            or not all(map(has_id, groups))
        ):
            raise ValueError("Duplicate or malformed Store flight")
        seen.add(flight)
        if name.strip().casefold() == FLIGHT_NAME.casefold() or group in groups:
            if match or name != FLIGHT_NAME or groups != [group]:
                raise ValueError("Ambiguous beta flight name or tester group")
            match = flight
    if not match:
        raise ValueError("Existing Store flights need review before creating a beta")
    return match


def main():
    group = require_group()
    secret = os.environ.pop("CLIENT_SECRET", "")
    output = os.environ.get("GITHUB_OUTPUT")
    if (
        os.environ.get("GITHUB_EVENT_NAME") != "push"
        or os.environ.get("GITHUB_REF") != "refs/heads/main"
        or os.environ.get("PRODUCT_ID") != MAPLE_PRODUCT
        or not has_id(secret)
        or not output
    ):
        raise ValueError("Beta flight discovery requires a configured Maple main push")

    require_published(MAPLE_PRODUCT)
    with open(output, "a", encoding="utf-8") as stream:
        flight = resolve_flight(group, list_flights(access_token(secret)))
        print(f"flight_id={flight}", file=stream)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, RuntimeError, TypeError) as error:
        sys.exit(f"Store flight discovery stopped: {error}")
    except (OSError, subprocess.SubprocessError):
        sys.exit("Store flight discovery failed. Check the CLI and workflow output.")
