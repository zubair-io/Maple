"""The core-freshness gate against real git history, including the #6225 + #6182 shape."""

import contextlib
import io
import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import yaml

import core_freshness as gate

os.environ["GIT_CONFIG_GLOBAL"] = os.devnull
os.environ["GIT_CONFIG_SYSTEM"] = os.devnull
ROOT = Path(gate.__file__).resolve().parent.parent
WORKFLOW = ROOT / ".github/workflows/core-freshness.yml"


class Repository:
    """A scratch repository whose `main` ref is also named origin/main."""

    def __init__(self, directory):
        self.directory = directory
        self.git("init", "-q", "-b", "main")
        self.git("config", "user.email", "test@example.com")
        self.git("config", "user.name", "test")
        self.commit("README.md", "base")

    def git(self, *args):
        output = subprocess.run(
            ["git", *args], cwd=self.directory, check=True, capture_output=True, text=True
        )
        return output.stdout.strip()

    def commit(self, path, subject):
        file = Path(self.directory) / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(f"{subject}\n{file.read_text() if file.exists() else ''}")
        self.git("add", path)
        self.git("commit", "-q", "-m", subject)
        return self.git("rev-parse", "HEAD")

    def publish_main(self):
        self.git("update-ref", "refs/remotes/origin/main", "main")

    def branch_from_main(self, name):
        self.git("checkout", "-q", "-b", name, "main")

    def back_to_main(self):
        self.git("checkout", "-q", "main")

    def verdict(self, head):
        self.publish_main()
        with contextlib.chdir(self.directory):
            return gate.verdict("origin/main", head)


class VerdictTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.repo = Repository(directory.name)

    def pull_request(self, path, main_changes):
        """A PR touching `path`, branched before `main_changes` landed on main."""
        self.repo.branch_from_main("pr")
        head = self.repo.commit(path, "pull request")
        self.repo.back_to_main()
        for changed in main_changes:
            self.repo.commit(changed, f"main: {changed}")
        return head

    def test_a_caller_branched_before_a_core_change_is_stale(self):
        head = self.pull_request(
            "src/desktop/src/thumbnail.rs", ["src/raw-pipeline/raw-core/src/preview.rs"]
        )
        commits = self.repo.verdict(head)
        self.assertEqual(len(commits), 1)
        self.assertIn("main: src/raw-pipeline/raw-core/src/preview.rs", commits[0])

    def test_rebasing_onto_main_clears_it(self):
        head = self.pull_request(
            "src/desktop/src/thumbnail.rs", ["src/raw-pipeline/raw-core/src/preview.rs"]
        )
        self.repo.git("checkout", "-q", "pr")
        self.repo.git("rebase", "-q", "main")
        self.assertEqual(self.repo.verdict("pr"), [])
        self.assertNotEqual(head, self.repo.git("rev-parse", "pr"))

    def test_a_core_change_branched_before_a_new_caller_is_stale(self):
        head = self.pull_request(
            "src/raw-pipeline/raw-core/src/preview.rs", ["src/desktop/src/thumbnail.rs"]
        )
        self.assertEqual(len(self.repo.verdict(head)), 1)

    def test_moving_a_file_out_of_the_core_still_counts_as_touching_it(self):
        self.repo.commit("src/raw-pipeline/moved.rs", "file in the core")
        self.repo.branch_from_main("pr")
        (Path(self.repo.directory) / "docs").mkdir()
        self.repo.git("mv", "src/raw-pipeline/moved.rs", "docs/moved.md")
        self.repo.git("commit", "-q", "-m", "move it out")
        head = self.repo.git("rev-parse", "HEAD")
        self.repo.back_to_main()
        self.repo.commit("src/raw-pipeline/raw-core/src/id.rs", "main: core change")
        self.assertEqual(len(self.repo.verdict(head)), 1)

    def test_a_non_ascii_core_path_is_seen(self):
        head = self.pull_request("src/raw-pipeline/caf\u00e9.rs", ["src/desktop/a.rs"])
        self.assertEqual(len(self.repo.verdict(head)), 1)

    def test_a_core_change_branched_before_another_core_change_is_stale(self):
        head = self.pull_request(
            "src/raw-pipeline/raw-core/src/preview.rs", ["src/raw-pipeline/raw-core/src/id.rs"]
        )
        self.assertEqual(len(self.repo.verdict(head)), 1)

    def test_every_dependant_tree_is_guarded_against_core_changes(self):
        for path in ("src/desktop/a.rs", "src/android/native/a.rs"):
            with self.subTest(path=path):
                self.setUp()
                head = self.pull_request(path, ["src/raw-pipeline/Cargo.lock"])
                self.assertEqual(len(self.repo.verdict(head)), 1)

    def test_a_pull_request_outside_the_core_and_its_dependants_is_never_stale(self):
        for path in ("docs/zoom.md", "src/web/a.ts", "src/api/a.ts", "src/android/app/a.kt"):
            with self.subTest(path=path):
                self.setUp()
                head = self.pull_request(path, ["src/raw-pipeline/raw-core/src/preview.rs"])
                self.assertEqual(self.repo.verdict(head), [])

    def test_unrelated_main_commits_do_not_make_a_pull_request_stale(self):
        for pr_path, main_change in (
            ("src/desktop/a.rs", "docs/zoom.md"),
            ("src/raw-pipeline/a.rs", "src/web/a.ts"),
            ("src/desktop/a.rs", "src/android/native/a.rs"),
            ("src/android/native/a.rs", "src/desktop/a.rs"),
        ):
            with self.subTest(pr=pr_path, main=main_change):
                self.setUp()
                head = self.pull_request(pr_path, [main_change])
                self.assertEqual(self.repo.verdict(head), [])

    def test_a_pull_request_on_current_main_passes(self):
        self.repo.commit("src/raw-pipeline/a.rs", "core change on main")
        self.repo.branch_from_main("pr")
        head = self.repo.commit("src/desktop/a.rs", "caller")
        self.assertEqual(self.repo.verdict(head), [])

    def test_only_commits_after_the_branch_point_count(self):
        self.repo.commit("src/raw-pipeline/a.rs", "core change before the branch")
        head = self.pull_request("src/desktop/a.rs", ["docs/zoom.md"])
        self.assertEqual(self.repo.verdict(head), [])

    def test_check_exit_status_and_message(self):
        head = self.pull_request("src/desktop/a.rs", ["src/raw-pipeline/a.rs"])
        self.repo.publish_main()
        for head_ref, status in ((head, 1), ("main", 0)):
            with self.subTest(head=head_ref):
                printed = io.StringIO()
                with contextlib.chdir(self.repo.directory), contextlib.redirect_stdout(printed):
                    self.assertEqual(gate.check("origin/main", head_ref), status)
                if status:
                    self.assertIn(gate.FIX, printed.getvalue())
                    self.assertIn("src/raw-pipeline/a.rs", printed.getvalue())
                else:
                    self.assertIn("nothing newer", printed.getvalue())

    def test_the_rebase_command_is_the_one_the_owner_asked_for(self):
        self.assertEqual(
            gate.FIX,
            "git fetch origin main && git rebase origin/main && git push --force-with-lease",
        )


class RerunTests(unittest.TestCase):
    def test_one_pull_request_failing_does_not_stop_the_rest(self):
        pulls = [{"number": 1, "headRefOid": "a"}, {"number": 2, "headRefOid": "b"}]
        seen = []

        def rerun_if_stale(repo, base, pull):
            seen.append(pull["number"])
            if pull["number"] == 1:
                raise subprocess.CalledProcessError(1, ["gh"])

        with (
            patch.object(gate, "gh_json", return_value=pulls),
            patch.object(gate, "rerun_if_stale", rerun_if_stale),
            contextlib.redirect_stderr(io.StringIO()) as errors,
        ):
            gate.rerun_stale_passes("owner/repo", "origin/main")
        self.assertEqual(seen, [1, 2])
        self.assertIn("Skipped PR #1", errors.getvalue())

    def test_only_a_passing_run_of_a_stale_pull_request_is_re_run(self):
        pull = {"number": 7, "headRefOid": "abc"}
        for conclusion, stale, expected in (
            ("success", ["x main commit"], True),
            ("success", [], False),
            ("failure", ["x main commit"], False),
            (None, ["x main commit"], False),
        ):
            with self.subTest(conclusion=conclusion, stale=bool(stale)):
                runs = {"workflow_runs": [{"id": 99, "conclusion": conclusion}]}
                with (
                    patch.object(gate, "gh_json", return_value=runs),
                    patch.object(gate, "verdict", return_value=stale) as verdict,
                    patch.object(gate.subprocess, "run") as run,
                ):
                    gate.rerun_if_stale("owner/repo", "origin/main", pull)
                if conclusion == "success":
                    verdict.assert_called_once_with("origin/main", "FETCH_HEAD")
                    self.assertEqual(
                        run.call_args_list[0].args[0],
                        ["git", "fetch", "--quiet", "origin", "refs/pull/7/head"],
                    )
                posted = [c.args[0] for c in run.call_args_list if "-X" in c.args[0]]
                self.assertEqual(
                    posted == [["gh", "api", "-X", "POST", "repos/owner/repo/actions/runs/99/rerun"]],
                    expected,
                )


class WorkflowTests(unittest.TestCase):
    def setUp(self):
        self.workflow = yaml.safe_load(WORKFLOW.read_text())
        self.triggers = self.workflow.get("on") or self.workflow[True]

    def test_it_runs_on_pull_requests_and_when_main_moves(self):
        self.assertEqual(self.triggers["push"]["branches"], ["main"])
        self.assertEqual(self.triggers["pull_request"]["branches"], ["main"])
        # No path filter: a required check that skips never reports.
        self.assertNotIn("paths", self.triggers["pull_request"])
        self.assertIn("synchronize", self.triggers["pull_request"]["types"])

    def test_the_check_job_has_the_required_check_name_and_reads_only(self):
        job = self.workflow["jobs"]["core-freshness"]
        self.assertNotIn("name", job)
        self.assertEqual(self.workflow["permissions"], {"contents": "read"})
        self.assertNotIn("permissions", job)
        self.assertEqual(self.triggers["merge_group"]["types"], ["checks_requested"])
        self.assertIn("edited", self.triggers["pull_request"]["types"])
        checkout = job["steps"][0]
        self.assertEqual(checkout["with"]["fetch-depth"], 0)
        self.assertIn("pull_request.head.sha", checkout["with"]["ref"])
        evaluated = [step for step in job["steps"] if "core_freshness.py" in step.get("run", "")]
        self.assertEqual(len(evaluated), 1)
        script = evaluated[0]["run"]
        # main's copy judges, falling back to the checkout's only while main has none.
        self.assertIn("git show origin/main:tools/core_freshness.py", script)
        self.assertEqual(script.count('check origin/main "$HEAD_SHA"'), 2)
        self.assertLess(script.index("git fetch --quiet origin main"), script.rindex("check origin/main"))
        self.assertEqual(evaluated[0]["if"], "github.event_name == 'pull_request'")

    def test_only_the_main_push_job_may_re_run_checks(self):
        job = self.workflow["jobs"]["rerun-stale"]
        self.assertEqual(job["if"], "github.event_name == 'push'")
        self.assertEqual(
            job["permissions"],
            {"actions": "write", "contents": "read", "pull-requests": "read"},
        )
        check = self.workflow["jobs"]["core-freshness"]
        self.assertEqual(check["if"], "github.event_name != 'push'")
        runs = [step["run"] for step in job["steps"] if "run" in step]
        self.assertEqual(runs, ["python3 tools/core_freshness.py rerun-stale"])

    def test_the_guarded_trees_are_the_ones_the_native_builds_read(self):
        self.assertEqual(gate.CORE, ("src/raw-pipeline/",))
        self.assertEqual(
            set(gate.DEPENDANTS), {"src/desktop/", "src/android/native/"}
        )
        for tree in (*gate.CORE, *gate.DEPENDANTS):
            with self.subTest(tree=tree):
                self.assertTrue((ROOT / tree).is_dir())


if __name__ == "__main__":
    unittest.main()
