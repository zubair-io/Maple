"""Fail a pull request whose checks ran on a base that lacks a newer shared-core change (#6232).

The shared Rust core (src/raw-pipeline) is compiled by the desktop (Windows, Linux and
macOS) and Android native builds. A PR that changes one side can pass its checks on a base from before a
PR that changes the other, and both then merge. This gate makes such a PR rebase first.
"""

import json
import os
import subprocess
import sys

CORE = ("src/raw-pipeline/",)
DEPENDANTS = ("src/desktop/", "src/android/native/")
FIX = "git fetch origin main && git rebase origin/main && git push --force-with-lease"


def touches(paths, prefixes):
    return any(path.startswith(prefixes) for path in paths)


def stale_against(pr_paths):
    """The path groups whose newer commits on main make this PR's checks stale."""
    if touches(pr_paths, CORE):
        return CORE + DEPENDANTS
    if touches(pr_paths, DEPENDANTS):
        return CORE
    return ()


def git_text(*args):
    output = subprocess.run(["git", *args], check=True, capture_output=True, text=True)
    return output.stdout


def git_lines(*args):
    return git_text(*args).splitlines()


def newer_main_commits(base, head, prefixes):
    """Commits on `base` after the point `head` branched from it that touch `prefixes`."""
    fork = git_lines("merge-base", base, head)[0]
    return git_lines("log", "--format=%h %s", f"{fork}..{base}", "--", *prefixes)


def verdict(base, head):
    """Empty when the PR may merge on its checks; otherwise the reasons it may not."""
    fork = git_lines("merge-base", base, head)[0]
    # -z: git otherwise quotes a non-ASCII path, which would hide it from the prefixes.
    changed = git_text("diff", "--name-only", "--no-renames", "-z", fork, head)
    pr_paths = changed.split("\0")[:-1]
    prefixes = stale_against(pr_paths)
    return newer_main_commits(base, head, prefixes) if prefixes else []


def message(commits):
    listing = "\n".join(f"  {commit}" for commit in commits)
    return (
        "This PR changes the shared native core or something that builds against it, and "
        "main has since gained changes to it that this PR's checks never ran with:\n"
        f"{listing}\n\nRebase and push so the checks run on the combined code:\n  {FIX}"
    )


def check(base, head):
    commits = verdict(base, head)
    print(message(commits) if commits else "Core freshness: nothing newer on main to rebase onto.")
    return 1 if commits else 0


def gh_json(*args):
    output = subprocess.run(["gh", *args], check=True, capture_output=True, text=True)
    return json.loads(output.stdout)


def rerun_stale_passes(repo, base):
    """After main moves: re-run the check of every open PR that has become stale.

    A check that already failed stays failed until the PR is pushed, so only a
    passing run needs another attempt to flip it.
    """
    pulls = gh_json(
        "pr", "list", "--repo", repo, "--base", "main", "--state", "open",
        "--limit", "200", "--json", "number,headRefOid",
    )
    for pull in pulls:
        try:
            rerun_if_stale(repo, base, pull)
        except subprocess.CalledProcessError as error:
            # One PR's failure must not leave the rest green on a stale base.
            print(f"Skipped PR #{pull['number']}: {error}", file=sys.stderr)


def rerun_if_stale(repo, base, pull):
    head = pull["headRefOid"]
    workflow = f"repos/{repo}/actions/workflows/core-freshness.yml"
    runs = gh_json("api", f"{workflow}/runs?head_sha={head}&event=pull_request")[
        "workflow_runs"
    ]
    if not runs or runs[0]["conclusion"] != "success":
        return
    subprocess.run(
        ["git", "fetch", "--quiet", "origin", f"refs/pull/{pull['number']}/head"],
        check=True,
    )
    if verdict(base, "FETCH_HEAD"):
        subprocess.run(
            ["gh", "api", "-X", "POST", f"repos/{repo}/actions/runs/{runs[0]['id']}/rerun"],
            check=True,
        )
        print(f"Re-running core freshness for PR #{pull['number']} ({head[:10]})")


def main(arguments):
    if len(arguments) == 3 and arguments[0] == "check":
        return check(arguments[1], arguments[2])
    if arguments == ["rerun-stale"]:
        rerun_stale_passes(os.environ["GITHUB_REPOSITORY"], "origin/main")
        return 0
    raise SystemExit("usage: core_freshness.py check <base> <head> | rerun-stale")


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
