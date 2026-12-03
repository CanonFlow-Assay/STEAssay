export type Level = "blocking" | "advisory";

export interface Span {
  readonly start: number;
  readonly end: number;
}

export interface Finding {
  readonly ruleId: string;
  readonly severity: Level;
  readonly message: string;
  readonly position: { readonly line: number; readonly column: number };
  readonly span: Span;
  readonly replacement?: string;
}

export type Decoded =
  | { readonly kind: "valid"; readonly findings: readonly Finding[] }
  | { readonly kind: "invalid" };

const record = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === "object" && !Array.isArray(value);

const integer = (value: unknown): value is number =>
  typeof value === "number" && Number.isSafeInteger(value) && value >= 0;

const isFinding = (value: unknown): value is Finding =>
  record(value) &&
  typeof value.ruleId === "string" &&
  typeof value.message === "string" &&
  (value.severity === "blocking" || value.severity === "advisory") &&
  record(value.position) &&
  integer(value.position.line) &&
  integer(value.position.column) &&
  record(value.span) &&
  integer(value.span.start) &&
  integer(value.span.end) &&
  value.span.end > value.span.start &&
  (value.replacement === undefined || typeof value.replacement === "string");

export function decode(input: unknown, length: number): Decoded {
  if (
    Array.isArray(input) &&
    input.every(isFinding) &&
    input.every(({ span }) => span.end <= length)
  ) {
    return { kind: "valid", findings: input };
  }
  return { kind: "invalid" };
}

interface Segment {
  readonly text: string;
  readonly level: Level | "plain";
}

export function segments(
  source: string,
  findings: readonly Finding[],
): readonly Segment[] {
  const visible = findings.slice(0, 300);
  const edges = [
    0,
    ...visible.flatMap(({ span }) => [span.start, span.end]),
    source.length,
  ];
  const positions = [...new Set(edges)].toSorted((left, right) => left - right);
  return positions.flatMap((start, index) => {
    const end = positions.at(index + 1);
    if (end === undefined) return [];
    const overlaps = visible.filter(
      ({ span }) => span.start < end && span.end > start,
    );
    const level = overlaps.some(({ severity }) => severity === "blocking")
      ? "blocking"
      : overlaps.length > 0
        ? "advisory"
        : "plain";
    const text = source.slice(start, end);
    return [{ level, text }];
  });
}

export function replaceRange(
  source: string,
  range: Span,
  replacement: string,
): string {
  return source.slice(0, range.start) + replacement + source.slice(range.end);
}
