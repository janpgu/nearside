"""Summarize recent GitHub Actions jobs from metadata, without downloading logs."""

import json
import os
from collections import defaultdict
from datetime import datetime
from statistics import median
from urllib.request import Request, urlopen


def seconds(item):
    return int(
        (
            datetime.fromisoformat(item["completed_at"])
            - datetime.fromisoformat(item["started_at"])
        ).total_seconds()
    )


def label(value):
    # Job names and step titles can come from PR workflow changes.
    clean = " ".join(value.split()).replace("|", "/").replace("`", "'")
    return f"`{clean[:90] or 'unnamed'}`"


def hits(runs, kind):
    samples = [
        step["conclusion"]
        for job in runs
        for step in job["steps"]
        if step["name"] == kind + " cache hit"
    ]
    return f"{samples.count('success')}/{len(samples)}" if samples else "—"


def summary(jobs):
    groups = defaultdict(list)
    for job in jobs:
        if job["conclusion"] == "success":
            groups[job["name"]].append(job)
    print("### Recent successful jobs")
    print(
        "Durations include cache uploads. Hits count exact matches among runs with cache reporting.\n"
    )
    print(
        "| Job | Runs | Median | Latest | Rust hits | Receiver hits | Slowest step on latest run |"
    )
    print("| --- | ---: | ---: | ---: | ---: | ---: | --- |")
    for name, runs in sorted(groups.items()):
        latest = max(runs, key=lambda job: job["completed_at"])
        timed = [
            step
            for step in latest["steps"]
            if step["conclusion"] == "success"
            and step.get("completed_at")
            and step.get("started_at")
        ]
        if not timed:
            continue
        slow = max(timed, key=seconds)

        print(
            f"| {label(name)} | {len(runs)} | {median(map(seconds, runs)):.0f}s "
            f"| [{seconds(latest)}s]({latest['html_url']}) | {hits(runs, 'Rust')} "
            f"| {hits(runs, 'Receiver')} | {label(slow['name'])} ({seconds(slow)}s) |"
        )
    if not groups:
        print("\nNo successful jobs in this sample.")


def fetch(path):
    request = Request(
        f"https://api.github.com/repos/{os.environ['GITHUB_REPOSITORY']}/actions/{path}",
        headers={"Authorization": "Bearer " + os.environ["GITHUB_TOKEN"]},
    )
    with urlopen(request, timeout=15) as response:
        return json.load(response)


if __name__ == "__main__":
    runs = fetch("runs?status=completed&per_page=30")["workflow_runs"]
    workflows = {
        "checks.yml",
        "windows.yml",
        "ios.yml",
        "simulator.yml",
        "installer.yml",
        "testflight.yml",
    }
    jobs = []
    for run in runs:
        if run["path"].split("/")[-1] in workflows:
            jobs.extend(fetch(f"runs/{run['id']}/jobs")["jobs"])
    summary(jobs)
