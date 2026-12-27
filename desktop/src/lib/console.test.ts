import assert from "node:assert/strict";
import test from "node:test";
import { parseConsoleLine } from "./console.ts";

test("parseConsoleLine formats Docker BuildKit stage and CACHED lines", () => {
  const copyRow = parseConsoleLine(
    "21:34:38 #12 [stage-0  8/11] COPY web/web_prep.sh /usr/local/bin/web_prep.sh",
    0,
  );
  assert.equal(copyRow.ts, "21:34:38");
  assert.equal(copyRow.context, "#12 · 8/11");
  assert.equal(copyRow.level, "info");
  assert.equal(copyRow.message, "COPY web/web_prep.sh /usr/local/bin/web_prep.sh");

  const cachedRow = parseConsoleLine("21:34:38 #12 CACHED", 1);
  assert.equal(cachedRow.ts, "21:34:38");
  assert.equal(cachedRow.context, "#12");
  assert.equal(cachedRow.level, "ok");
  assert.equal(cachedRow.message, "CACHED");
});

test("parseConsoleLine formats Docker Compose lifecycle and stream lines", () => {
  const startedRow = parseConsoleLine("21:34:50 Container ianseo-web-1  Started", 0);
  assert.equal(startedRow.ts, "21:34:50");
  assert.equal(startedRow.service, "web");
  assert.equal(startedRow.level, "ok");
  assert.equal(startedRow.context, "ianseo-web-1");

  const dbErrRow = parseConsoleLine("ianseo-db-1 | [ERROR] mysql: Access denied", 1);
  assert.equal(dbErrRow.service, "db");
  assert.equal(dbErrRow.level, "error");
  assert.equal(dbErrRow.context, "mysql");
  assert.equal(dbErrRow.message, "Access denied");
});

test("parseConsoleLine strips ANSI sequences cleanly", () => {
  const row = parseConsoleLine("\x1b[32m21:35:00 [OK] backup: export terminé\x1b[0m", 0);
  assert.equal(row.ts, "21:35:00");
  assert.equal(row.level, "ok");
  assert.equal(row.context, "backup");
  assert.equal(row.message, "export terminé");
});
