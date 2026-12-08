import { describe, expect, it } from "vitest";
import type { PackageClient, PackageMountContext } from "@teamarness/package-ui-sdk";
import { mount } from "./index";

type Request = { operation: string; payload: unknown };
type FakeListener = () => void;

class FakeElement {
  readonly children: FakeElement[] = [];
  readonly attributes = new Map<string, string>();
  readonly style: Record<string, string> = {};
  readonly listeners = new Map<string, FakeListener[]>();
  parent: FakeElement | undefined;
  textContent = "";
  value = "";
  id = "";
  htmlFor = "";
  type = "";
  hidden = false;
  disabled = false;
  removeCount = 0;

  constructor(readonly tagName: string) {}

  append(...nodes: FakeElement[]): void {
    for (const node of nodes) {
      node.parent = this;
      this.children.push(node);
    }
  }

  replaceChildren(...nodes: FakeElement[]): void {
    for (const child of this.children) child.parent = undefined;
    this.children.length = 0;
    this.append(...nodes);
  }

  remove(): void {
    this.removeCount += 1;
    if (!this.parent) return;
    const index = this.parent.children.indexOf(this);
    if (index >= 0) this.parent.children.splice(index, 1);
    this.parent = undefined;
  }

  setAttribute(name: string, value: string): void {
    this.attributes.set(name, value);
  }

  getAttribute(name: string): string | null {
    return this.attributes.get(name) ?? null;
  }

  addEventListener(name: string, listener: FakeListener): void {
    this.listeners.set(name, [...(this.listeners.get(name) ?? []), listener]);
  }

  click(): void {
    for (const listener of this.listeners.get("click") ?? []) listener();
  }
}

class FakeDocument {
  createElement(tagName: string): FakeElement {
    return new FakeElement(tagName);
  }
}

const fakeDocument = new FakeDocument();
globalThis.document = fakeDocument as unknown as Document;

describe("Emojart Package UI", () => {
  it("reads saved art and requests the first draft on mount", async () => {
    const { root, requests } = context();
    await mount(root.context);

    expect(requests).toEqual([
      { operation: "emojart.read", payload: {} },
      { operation: "emojart.generate", payload: { algorithm: "waves", palette: "garden" } },
    ]);
    const selects = descendants(root.element, (element) => element.tagName === "select");
    expect(selects).toHaveLength(2);
    expect(selects.every((select) => select.parent?.tagName === "label")).toBe(true);
    expect(selects.every((select) => select.parent?.style.position === undefined)).toBe(true);
    const grid = find(root.element, (element) => element.getAttribute("role") === "img");
    expect(grid).toBeDefined();
    if (!grid) throw new Error("missing artwork grid");
    expect(grid.children).toHaveLength(192);
    expect(grid.children.every((cell) => cell.getAttribute("aria-hidden") === "true")).toBe(true);
    expect(find(root.element, (element) => element.tagName === "p" && element.getAttribute("role") !== "alert")?.textContent).toBe("Waves · Garden");
  });

  it("preserves selected controls when generating", async () => {
    const { root, requests } = context();
    await mount(root.context);
    const selects = descendants(root.element, (element) => element.tagName === "select");
    selects[0].value = "moon";
    selects[1].value = "spiral";
    buttons(root.element)[0].click();
    await settle();

    expect(requests.at(-1)).toEqual({
      operation: "emojart.generate",
      payload: { algorithm: "spiral", palette: "moon" },
    });
  });

  it("saves using the current recipe", async () => {
    const { root, requests } = context();
    await mount(root.context);
    const selects = descendants(root.element, (element) => element.tagName === "select");
    selects[0].value = "fruit";
    selects[1].value = "patchwork";
    buttons(root.element)[1].click();
    await settle();

    expect(requests.at(-1)).toEqual({
      operation: "emojart.save",
      payload: { algorithm: "patchwork", palette: "fruit" },
    });
  });

  it("displays selected saved art without generating a replacement", async () => {
    const saved = piece("saved-1", "ripples", "ocean");
    const { root, requests } = context([saved]);
    await mount(root.context);
    const requestCount = requests.length;
    const savedButton = buttons(root.element).at(-1);
    savedButton?.click();
    await settle();

    expect(requests).toHaveLength(requestCount);
    expect(find(root.element, (element) => element.getAttribute("role") === "img" && element.getAttribute("aria-label")?.startsWith("Saved artwork") === true)).toBeDefined();
  });

  it("shows request errors visibly", async () => {
    const { root } = context([], new Error("backend unavailable"));
    await mount(root.context);

    const error = find(root.element, (element) => element.getAttribute("role") === "alert");
    expect(error).toBeDefined();
    if (!error) throw new Error("missing request error");
    expect(error.hidden).toBe(false);
    expect(error.textContent).toBe("Request error: emojart.generate");
  });

  it("returns an idempotent unmount function", async () => {
    const { root } = context();
    const unmount = await mount(root.context);
    const article = root.element.children[0];
    unmount();
    unmount();

    expect(root.element.children).toHaveLength(0);
    expect(article.removeCount).toBe(1);
  });
});

function context(
  savedPieces: readonly TestPiece[] = [],
  generateError?: Error,
): {
  root: { element: FakeElement; context: PackageMountContext };
  requests: Request[];
} {
  const requests: Request[] = [];
  const client: PackageClient = {
    request: async <TResponse>(operation: string, payload: unknown): Promise<TResponse> => {
      requests.push({ operation, payload });
      if (operation === "emojart.read") return { schemaVersion: 1, generatorVersion: 1, pieces: savedPieces } as TResponse;
      if (operation === "emojart.generate" && generateError) throw generateError;
      if (operation === "emojart.save") return piece("saved-new", "waves", "garden") as TResponse;
      return piece(undefined, "waves", "garden") as TResponse;
    },
    subscribe: async () => ({ close: async () => undefined }),
  };
  const element = new FakeElement("shadow-root");
  const context = {
    root: element,
    package: { displayName: "Emojart" },
    workspace: { id: "workspace", name: "Test" },
    uiHostVersion: 1,
    themeTokens: [],
    client,
  } as unknown as PackageMountContext;
  return { root: { element, context }, requests };
}

type TestPiece = {
  id?: string;
  generatorVersion: 1;
  seed: number;
  algorithm: "waves" | "ripples" | "spiral" | "patchwork";
  palette: "garden" | "ocean" | "moon" | "fruit";
  cells: readonly string[];
};

function piece(
  id: string | undefined,
  algorithm: TestPiece["algorithm"],
  palette: TestPiece["palette"],
): TestPiece {
  return {
    ...(id ? { id } : {}),
    generatorVersion: 1,
    seed: 42,
    algorithm,
    palette,
    cells: Array.from({ length: 192 }, () => "🌱"),
  };
}

function buttons(root: FakeElement): FakeElement[] {
  return descendants(root, (element) => element.tagName === "button");
}

function descendants(root: FakeElement, predicate: (element: FakeElement) => boolean): FakeElement[] {
  return root.children.flatMap((child) => [
    ...(predicate(child) ? [child] : []),
    ...descendants(child, predicate),
  ]);
}

function find(root: FakeElement, predicate: (element: FakeElement) => boolean): FakeElement | undefined {
  return descendants(root, predicate)[0];
}

async function settle(): Promise<void> {
  await new Promise((resolve) => setTimeout(resolve, 0));
}
