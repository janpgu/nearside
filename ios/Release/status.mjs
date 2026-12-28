import { sign } from "node:crypto";
import { appendFileSync } from "node:fs";
import { setTimeout as delay } from "node:timers/promises";
import { pathToFileURL } from "node:url";

function token() {
  const { ASC_KEY_ID, ASC_ISSUER_ID, ASC_PRIVATE_KEY } = process.env;
  const now = Math.floor(Date.now() / 1000);
  const encode = (value) =>
    Buffer.from(JSON.stringify(value)).toString("base64url");
  const header = encode({ alg: "ES256", kid: ASC_KEY_ID, typ: "JWT" });
  const claims = encode({
    iss: ASC_ISSUER_ID,
    iat: now,
    exp: now + 600,
    aud: "appstoreconnect-v1",
  });
  const payload = header + "." + claims;
  const signature = sign("sha256", Buffer.from(payload), {
    key: ASC_PRIVATE_KEY,
    dsaEncoding: "ieee-p1363",
  });
  return payload + "." + signature.toString("base64url");
}

export function status({ data, included = [] }, version, number) {
  const related = (ref) =>
    included.find((item) => item.type === ref?.type && item.id === ref.id);
  const build = data.find(
    (item) =>
      item.attributes.version === number &&
      related(item.relationships.preReleaseVersion.data)?.attributes.version ===
        version,
  );
  if (!build) return "PROCESSING";
  const state = build.attributes.processingState;
  if (state !== "VALID") return state;
  return (
    related(build.relationships.buildBetaDetail?.data)?.attributes
      .internalBuildState ?? "PROCESSING"
  );
}

async function report(version, number) {
  const authorization = "Bearer " + token();
  async function get(path, params) {
    const url = new URL(path, "https://api.appstoreconnect.apple.com/v1/");
    url.search = new URLSearchParams(params);
    const response = await fetch(url, {
      headers: { authorization },
      redirect: "error",
      signal: AbortSignal.timeout(10000),
    });
    if (!response.ok) throw new Error("Status unavailable");
    return response.json();
  }

  const apps = await get("apps", {
    "filter[bundleId]": "app.nearside.companion",
  });
  const id = apps.data[0]?.id;
  if (!id || !/^\d+$/.test(id)) throw new Error("Missing app");
  let state;
  for (let attempt = 0; attempt < 10; attempt++) {
    if (attempt) await delay(15000);
    const builds = await get("builds", {
      "filter[app]": id,
      "filter[version]": number,
      include: "preReleaseVersion,buildBetaDetail",
    });
    state = status(builds, version, number);
    if (state !== "PROCESSING") break;
  }
  const message = {
    PROCESSING: "Still processing. Check again in App Store Connect.",
    MISSING_EXPORT_COMPLIANCE:
      "Missing compliance. Open Manage for this build.",
    IN_EXPORT_COMPLIANCE_REVIEW: "Apple is reviewing export compliance.",
    READY_FOR_BETA_TESTING:
      "Ready to test. Check the Internal group assignment.",
    IN_BETA_TESTING: "Available to assigned internal testers in TestFlight.",
  }[state];
  const result =
    message ?? "Build unavailable. Check Apple's processing details.";
  const link =
    "https://appstoreconnect.apple.com/apps/" + id + "/testflight/ios";
  appendFileSync(
    process.env.GITHUB_STEP_SUMMARY,
    "### [TestFlight " +
      version +
      " (" +
      number +
      ")](" +
      link +
      ")\n\n" +
      result +
      "\n",
  );
  console.log(result);
  if (!message) process.exitCode = 1;
}

// A read failure after a successful upload must not prompt a duplicate upload.
if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  report(...process.argv.slice(2)).catch(() => {
    const warning =
      "Uploaded. Could not read processing status. Check App Store Connect.";
    console.log("::warning::" + warning);
    appendFileSync(process.env.GITHUB_STEP_SUMMARY, warning + "\n");
  });
}
