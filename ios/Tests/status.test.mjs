import assert from "node:assert/strict";
import test from "node:test";
import { status } from "../Release/status.mjs";

function response(state, processingState = "VALID") {
  const release = { type: "preReleaseVersions", id: "1" };
  const detail = { type: "buildBetaDetails", id: "2" };
  return {
    data: [
      {
        attributes: { version: "3", processingState },
        relationships: {
          preReleaseVersion: { data: release },
          buildBetaDetail: { data: detail },
        },
      },
    ],
    included: [
      { ...release, attributes: { version: "0.15.0" } },
      { ...detail, attributes: { internalBuildState: state } },
    ],
  };
}

test("wait for the exact release and build", () => {
  const ready = response("IN_BETA_TESTING");
  for (const [data, version, build] of [
    [{ data: [] }, "0.15.0", "3"],
    [ready, "0.14.0", "3"],
    [ready, "0.15.0", "4"],
  ]) {
    assert.equal(status(data, version, build), "PROCESSING");
  }
});

test("distinguish processing failures, compliance, readiness and actual testing", () => {
  for (const state of ["FAILED", "INVALID", "PROCESSING"]) {
    assert.equal(
      status(response("IN_BETA_TESTING", state), "0.15.0", "3"),
      state,
    );
  }
  for (const state of [
    "MISSING_EXPORT_COMPLIANCE",
    "READY_FOR_BETA_TESTING",
    "IN_BETA_TESTING",
  ]) {
    assert.equal(status(response(state), "0.15.0", "3"), state);
  }
});
