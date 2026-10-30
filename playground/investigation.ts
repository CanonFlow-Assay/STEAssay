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
