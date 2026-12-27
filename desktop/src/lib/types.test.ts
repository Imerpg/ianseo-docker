import test from "node:test";
import assert from "node:assert/strict";
import { MASKED_SECRET, normalizeAppError } from "./types.ts";

test("normalizeAppError preserves structured AppError payloads", () => {
  const structured = {
    kind: "portInUse",
    title: "Port occupé",
    message: "Le port 80 est déjà utilisé.",
    suggestion: "Passez sur le port 8080.",
    remediation: "switchPort",
    suggestedPort: 8080,
    technicalDetails: "bind: address already in use",
  };
  assert.deepEqual(normalizeAppError(structured), structured);
});

test("normalizeAppError wraps strings and Error instances cleanly", () => {
  const fromStr = normalizeAppError("Erreur brute");
  assert.equal(fromStr.kind, "unknown");
  assert.equal(fromStr.message, "Erreur brute");
  assert.equal(fromStr.remediation, "retry");

  const fromErr = normalizeAppError(new Error("Échec réseau"));
  assert.equal(fromErr.kind, "unknown");
  assert.equal(fromErr.message, "Échec réseau");
});

test("MASKED_SECRET matches backend sentinel contract", () => {
  assert.equal(MASKED_SECRET, "__IANSEO_SECRET_MASKED__");
});
