import { decode, replaceRange, segments, type Finding } from "./preview.js";

const defaultPolicy = {
  version: 2,
  profile: "new",
  includeGlobs: ["**/*.md"],
  glossaryPath: "glossary.json",
  vocabularyPath: "vocabulary.json",
  rules: {
    "STE-S01": { maxWords: 16 },
    "STE-S09": { markers: ["requirement"], modals: ["must", "shall"] },
  },
};
const defaultGlossary = {
  abbreviations: { API: "application programming interface" },
};
const defaultVocabulary = {
  bannedTerms: ["very"],
  deprecatedTerms: [{ term: "whitelist", replacement: "allow list" }],
  imperativeVerbs: ["open", "check", "close"],
  terminology: [{ canonical: "service", inconsistent: ["daemon"] }],
};
const samples = new Map([
  [
    "review",
    "# Restart the service\n\nOpen the panel and check the very old whitelist.\n\nThe daemon was started.\n\nThe requirement applies to the API.\n",
  ],
  [
    "clean",
    "# Restart the service\n\nOpen the panel.\n\nCheck the allow list.\n\nThe operator must restart the API service.\n",
  ],
  [
    "unicode",
    "# Handle a file\n\n🙂 Open the whitelist.\n\nThe file name is café.\n",
  ],
]);

const source = document.querySelector("#source");
const mirror = document.querySelector("#mark-layer");
const policy = document.querySelector("#policy");
const glossary = document.querySelector("#glossary");
const vocabulary = document.querySelector("#vocabulary");
const example = document.querySelector("#example");
const findings = document.querySelector("#findings");
const result = document.querySelector("#result");

interface Engine {
  readonly default: () => Promise<unknown>;
  readonly preview: (
    text: string,
    policy: string,
    glossary: string,
    vocabulary: string,
  ) => unknown;
}

const engineShape = (value: unknown): value is Engine =>
  value !== null &&
  typeof value === "object" &&
  "default" in value &&
  typeof value.default === "function" &&
  "preview" in value &&
  typeof value.preview === "function";

function textElement(tag: string, content: string): HTMLElement {
  const element = document.createElement(tag);
  element.textContent = content;
  return element;
}

function findingRow(
  finding: Finding,
  select: () => void,
  apply: (replacement: string) => void,
): HTMLElement {
  const item = document.createElement("li");
  item.className = finding.severity;
  const title = textElement(
    "p",
    finding.severity === "blocking" ? "Blocking" : "Advisory",
  );
  title.className = "severity";
  const message = textElement("p", finding.message);
  const actions = document.createElement("div");
  actions.className = "finding-actions";
  const jump = document.createElement("button");
  jump.type = "button";
  jump.textContent = `Line ${finding.position.line} · ${finding.ruleId}`;
  jump.addEventListener("click", select);
  actions.append(jump);
  const replacement = finding.replacement;
  if (replacement !== undefined) {
    const use = document.createElement("button");
    use.type = "button";
    use.textContent = `Use ${replacement}`;
    use.addEventListener("click", () => apply(replacement));
    actions.append(use);
  }
  item.append(title, message, actions);
  return item;
}

async function start(): Promise<void> {
  if (
    !(source instanceof HTMLTextAreaElement) ||
    !(policy instanceof HTMLTextAreaElement) ||
    !(glossary instanceof HTMLTextAreaElement) ||
    !(vocabulary instanceof HTMLTextAreaElement) ||
    !(example instanceof HTMLSelectElement) ||
    !(mirror instanceof HTMLElement) ||
    !(findings instanceof HTMLElement) ||
    !(result instanceof HTMLElement)
  )
    return;

  const editor = source;
  const highlights = mirror;
  const selector = example;
  const policyInput = policy;
  const glossaryInput = glossary;
  const vocabularyInput = vocabulary;
  const message = result;
  const list = findings;
  const initial = samples.get(selector.value) ?? "";
  editor.value = initial;
  policyInput.value = JSON.stringify(defaultPolicy, null, 2);
  glossaryInput.value = JSON.stringify(defaultGlossary, null, 2);
  vocabularyInput.value = JSON.stringify(defaultVocabulary, null, 2);

  try {
    const bindingPath = "./pkg/steassay_web.js";
    const candidate: unknown = await import(bindingPath);
    if (!engineShape(candidate)) {
      message.textContent = "ToolFailure. The preview engine is unavailable.";
      return;
    }
    await candidate.default();
    const sync = () => {
      highlights.scrollTop = editor.scrollTop;
      highlights.scrollLeft = editor.scrollLeft;
    };
    const scan = () => {
      const input = editor.value;
      highlights.replaceChildren();
      list.replaceChildren();
      try {
        const wire = candidate.preview(
          input,
          policyInput.value,
          glossaryInput.value,
          vocabularyInput.value,
        );
        const encoded: unknown =
          typeof wire === "string" ? JSON.parse(wire) : null;
        const outcome = decode(encoded, input.length);
        if (outcome.kind === "invalid") {
          message.textContent =
            "ToolFailure. The preview response was invalid.";
          return;
        }
        const count = outcome.findings.filter(
          ({ severity }) => severity === "blocking",
        ).length;
        const guidance = outcome.findings.length - count;
        const limit =
          outcome.findings.length > 300 ? " Showing the first 300." : "";
        message.textContent = `${count} blocking · ${guidance} advisory.${limit}`;
        for (const segment of segments(input, outcome.findings)) {
          if (segment.level === "plain") {
            highlights.append(document.createTextNode(segment.text));
          } else {
            const mark = textElement("mark", segment.text);
            mark.className = segment.level;
            highlights.append(mark);
          }
        }
        highlights.append(document.createTextNode("\n"));
        sync();
        for (const finding of outcome.findings.slice(0, 300)) {
          const select = () => {
            editor.focus();
            editor.setSelectionRange(finding.span.start, finding.span.end);
          };
          const apply = (replacement: string) => {
            if (editor.value === input) {
              editor.value = replaceRange(input, finding.span, replacement);
              selector.value = "custom";
              editor.focus();
              editor.setSelectionRange(
                finding.span.start,
                finding.span.start + replacement.length,
              );
              scan();
            }
          };
          list.append(findingRow(finding, select, apply));
        }
      } catch (reason) {
        const detail =
          reason instanceof Error
            ? reason.message
            : "Check the Markdown and project data.";
        message.textContent = `Inconclusive. ${detail}`;
      }
    };
    editor.addEventListener("scroll", sync);
    editor.addEventListener("input", () => {
      selector.value = "custom";
      scan();
    });
    selector.addEventListener("change", () => {
      const sample = samples.get(selector.value);
      if (sample !== undefined) {
        editor.value = sample;
        editor.scrollTop = 0;
        scan();
      }
    });
    for (const field of [policyInput, glossaryInput, vocabularyInput]) {
      field.addEventListener("input", scan);
    }
    scan();
  } catch {
    message.textContent = "ToolFailure. The WebAssembly engine could not load.";
  }
}

void start();
