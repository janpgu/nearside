import io
import unittest
from contextlib import redirect_stdout

from performance import summary


def job(duration, cache=None):
    begin = "2026-01-01T10:00:00Z"
    end = f"2026-01-01T10:00:{duration:02d}Z"
    step = {
        "name": "Build",
        "started_at": begin,
        "completed_at": end,
        "conclusion": "success",
    }
    steps = [step]
    if cache:
        steps.append({"name": "Rust cache hit", "conclusion": cache})
    return dict(
        step, name="desktop", steps=steps, html_url="https://github.com/example"
    )


class Performance(unittest.TestCase):
    def test_only_instrumented_runs_count_toward_cache_ratio(self):
        runs = [
            job(35),
            job(30, "success"),
            job(40, "skipped"),
            job(59) | {"conclusion": "failure"},
        ]
        with redirect_stdout(io.StringIO()) as table:
            summary(runs)
        self.assertIn("3 | 35s | [40s]", table.getvalue())
        self.assertIn("1/2 | —", table.getvalue())
        self.assertIn("Build", table.getvalue())

    def test_job_metadata_cannot_insert_summary_rows(self):
        with redirect_stdout(io.StringIO()) as table:
            summary([job(5) | {"name": "bad|name\n# fake heading"}])
        self.assertNotIn("bad|name", table.getvalue())
        self.assertNotIn("\n# fake", table.getvalue())


if __name__ == "__main__":
    unittest.main()
