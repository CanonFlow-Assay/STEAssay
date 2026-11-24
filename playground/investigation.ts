import {
  previewMarkdown,
  type PlaygroundPolicy,
  type PreviewResult,
} from "./preview.js";

export type WritingInvestigation =
  | { readonly kind: "ContextRequired"; readonly reason: string }
  | {
      readonly kind: "ReviewFinding";
      readonly ruleId: string;
      readonly instruction: string;
    }
  | { readonly kind: "AuthorReview"; readonly reason: string };

export interface WritingReview {
  readonly authority: "non-authoritative-preview";
  readonly snapshot: string;
  readonly before: PreviewResult;
  readonly after: PreviewResult;
  readonly next: WritingInvestigation;
}

export const writingSnapshot = (
  markdown: string,
  policy: PlaygroundPolicy,
): string => JSON.stringify({ markdown, policy });

export const reviewWriting = (
  markdown: string,
  policy: PlaygroundPolicy,
): WritingReview => {
  const before = previewMarkdown(markdown, policy);
  const after = previewMarkdown(before.correctedMarkdown, policy);
  const first =
    after.findings.find((finding) => finding.severity === "blocking") ??
    after.findings[0];
  const next: WritingInvestigation =
    markdown.trim() === ""
      ? {
          kind: "ContextRequired",
          reason:
            "Supply the document and its project-owned requirements before reviewing.",
        }
      : first === undefined
        ? {
            kind: "AuthorReview",
            reason:
              "The preview observed no remaining finding. Review meaning, requirements and scope separately; no verification receipt is granted.",
          }
        : {
            kind: "ReviewFinding",
            ruleId: first.ruleId,
            instruction: first.manualInstruction,
          };
  return {
    authority: "non-authoritative-preview",
    snapshot: writingSnapshot(markdown, policy),
    before,
    after,
    next,
  };
};

export const selectWritingInvestigation = (
  review: WritingReview,
  markdown: string,
  policy: PlaygroundPolicy,
  remainingBudget: number,
): WritingInvestigation => {
  if (review.snapshot !== writingSnapshot(markdown, policy))
    return {
      kind: "ContextRequired",
      reason:
        "The document or policy changed. Run a fresh review before selecting an investigation.",
    };
  if (!Number.isSafeInteger(remainingBudget) || remainingBudget < 1)
    return {
      kind: "ContextRequired",
      reason:
        "The review budget is exhausted or invalid. Request local review.",
    };
  return review.next;
};

export type PreviewPolicyValidation =
  | { readonly kind: "PolicyAccepted"; readonly policy: PlaygroundPolicy }
  | {
      readonly kind: "PolicyRejected";
      readonly issues: readonly string[];
      readonly next: WritingInvestigation;
    };

const hasOwnData = (
  target: object,
  key: string,
): { readonly ok: true; readonly value: unknown } | { readonly ok: false } => {
  try {
    const descriptor = Object.getOwnPropertyDescriptor(target, key);
    if (!descriptor || !("value" in descriptor)) return { ok: false };
    return { ok: true, value: descriptor.value };
  } catch {
    return { ok: false };
  }
};

export const validatePreviewPolicyInput = (
  raw: unknown,
): PreviewPolicyValidation => {
  if (raw === null || typeof raw !== "object" || Array.isArray(raw)) {
    return {
      kind: "PolicyRejected",
      issues: ["invalid-policy:root"],
      next: {
        kind: "ContextRequired",
        reason:
          "Preview policy input is missing or not a plain object (invalid-policy:root).",
      },
    };
  }
  const issues: string[] = [];
  const maxWordsProp = hasOwnData(raw, "maxWords");
  if (
    !maxWordsProp.ok ||
    typeof maxWordsProp.value !== "number" ||
    !Number.isSafeInteger(maxWordsProp.value) ||
    maxWordsProp.value < 1 ||
    maxWordsProp.value > 100
  ) {
    issues.push("invalid-range:maxWords");
  }

  const glossaryProp = hasOwnData(raw, "glossary");
  if (
    !glossaryProp.ok ||
    glossaryProp.value === null ||
    typeof glossaryProp.value !== "object" ||
    Array.isArray(glossaryProp.value)
  ) {
    issues.push("invalid-section:glossary");
  } else {
    const abbrProp = hasOwnData(glossaryProp.value, "abbreviations");
    if (
      !abbrProp.ok ||
      abbrProp.value === null ||
      typeof abbrProp.value !== "object" ||
      Array.isArray(abbrProp.value)
    ) {
      issues.push("invalid-map:glossary.abbreviations");
    }
  }

  const vocabProp = hasOwnData(raw, "vocabulary");
  if (
    !vocabProp.ok ||
    vocabProp.value === null ||
    typeof vocabProp.value !== "object" ||
    Array.isArray(vocabProp.value)
  ) {
    issues.push("invalid-section:vocabulary");
  } else {
    for (const listName of ["bannedTerms", "deprecatedTerms", "terminology"]) {
      const listProp = hasOwnData(vocabProp.value, listName);
      if (!listProp.ok || !Array.isArray(listProp.value)) {
        issues.push(`invalid-list:vocabulary.${listName}`);
      }
    }
  }

  if (issues.length > 0) {
    const joined = issues.join(";");
    return {
      kind: "PolicyRejected",
      issues,
      next: {
        kind: "ContextRequired",
        reason: `Preview policy validation failed (${joined}); supply complete policy data without guessing repairs.`,
      },
    };
  }
  return {
    kind: "PolicyAccepted",
    policy: raw as PlaygroundPolicy,
  };
};
