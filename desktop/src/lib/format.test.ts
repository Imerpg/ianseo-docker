import test from "node:test";
import assert from "node:assert/strict";
import {
  formatSize,
  formatSizeDisplay,
  levelLabel,
  prefixTimestamp,
  serviceLabel,
} from "./format.ts";

test("formatSize formats bytes in French units (o, Ko, Mo, Go)", () => {
  assert.equal(formatSize(0), "0 o");
  assert.equal(formatSize(512), "512 o");
  assert.equal(formatSize(1024), "1.0 Ko");
  assert.equal(formatSize(43520), "42.5 Ko");
  assert.equal(formatSize(1024 * 1024 * 2.5), "2.5 Mo");
  assert.equal(formatSize(1024 * 1024 * 1024 * 1.5), "1.5 Go");
});

test("formatSizeDisplay normalizes English container CLI units to French", () => {
  assert.equal(formatSizeDisplay("42.5 KB"), "42.5 Ko");
  assert.equal(formatSizeDisplay("1.8 MB"), "1.8 Mo");
  assert.equal(formatSizeDisplay("2.0 GB"), "2.0 Go");
  assert.equal(formatSizeDisplay("512 B"), "512 o");
  assert.equal(formatSizeDisplay("-"), null);
  assert.equal(formatSizeDisplay(null), null);
  assert.equal(formatSizeDisplay(""), null);
});

test("serviceLabel and levelLabel map known services and severities", () => {
  assert.equal(serviceLabel("web"), "Serveur");
  assert.equal(serviceLabel("db"), "Base");
  assert.equal(serviceLabel("other"), "Système");

  assert.equal(levelLabel("error"), "ERREUR");
  assert.equal(levelLabel("warn"), "ALERTE");
  assert.equal(levelLabel("ok"), "OK");
  assert.equal(levelLabel("info"), "INFO");
  assert.equal(levelLabel("other"), "LOG");
});

test("prefixTimestamp preserves existing timestamps and prefixes bare lines", () => {
  const fixed = new Date("2026-12-27T09:15:30Z");
  const expectedPrefix = fixed.toTimeString().slice(0, 8);
  assert.equal(prefixTimestamp("Starting Apache", fixed), `${expectedPrefix} Starting Apache`);
  assert.equal(
    prefixTimestamp("2026-12-27T09:15:30Z [INFO] Ready", fixed),
    "2026-12-27T09:15:30Z [INFO] Ready",
  );
  assert.equal(prefixTimestamp("09:15:30 Already stamped", fixed), "09:15:30 Already stamped");
});
