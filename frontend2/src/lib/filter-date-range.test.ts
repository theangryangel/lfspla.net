import { strict as assert } from "node:assert";
import { test } from "node:test";
import {
  dateInput,
  dateRangeValues,
  dateRangeSummary,
} from "./filter-date-range.ts";

test("submission date ranges include the final UTC day and accept either bound", () => {
  assert.deepEqual(dateRangeValues("2024-02-28", "2024-02-29"), [
    "2024-02-28T00:00:00.000Z",
    "2024-03-01T00:00:00.000Z",
  ]);
  assert.deepEqual(dateRangeValues("2024-03-01", ""), [
    "2024-03-01T00:00:00.000Z",
    "",
  ]);
  assert.deepEqual(dateRangeValues("", "2024-02-29"), [
    "",
    "2024-03-01T00:00:00.000Z",
  ]);
  assert.deepEqual(dateRangeValues("", ""), ["", ""]);
  assert.equal(dateRangeValues("2024-02-30", "2024-03-01"), undefined);
  assert.equal(dateRangeValues("2024-03-01", "2024-02-29"), undefined);
  assert.equal(dateRangeValues("not-a-date", ""), undefined);
});

test("exclusive API end dates round trip to inclusive form dates", () => {
  assert.equal(dateInput("2024-03-01T00:00:00Z", true), "2024-02-29");
  const dates = dateRangeValues("2024-02-29", "2024-02-29")!;
  assert.equal(dateInput(dates[0]), "2024-02-29");
  assert.equal(dateInput(dates[1], true), "2024-02-29");
  assert.equal(dateInput("invalid"), "");
  assert.doesNotThrow(() => dateRangeSummary("invalid", ""));
});
