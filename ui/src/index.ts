import type { PackageMountContext, PackageUnmount } from "@teamarness/package-ui-sdk";

type Algorithm = "waves" | "ripples" | "spiral" | "patchwork";
type Palette = "garden" | "ocean" | "moon" | "fruit";
type Recipe = Readonly<{ algorithm: Algorithm; palette: Palette }>;
type Piece = Readonly<Recipe & {
  generatorVersion: 1;
  seed: number;
  cells: readonly string[];
}>;
type SavedPiece = Readonly<Piece & { id: string }>;
type SavedDocument = Readonly<{
  schemaVersion: 1;
  generatorVersion: 1;
  pieces: readonly SavedPiece[];
}>;

const algorithms: readonly (readonly [Algorithm, string])[] = [
  ["waves", "Waves"],
  ["ripples", "Ripples"],
  ["spiral", "Spiral"],
  ["patchwork", "Patchwork"],
];
const palettes: readonly (readonly [Palette, string])[] = [
  ["garden", "Garden"],
  ["ocean", "Ocean"],
  ["moon", "Moon"],
  ["fruit", "Fruit"],
];

export async function mount(context: PackageMountContext): Promise<PackageUnmount> {
  const article = document.createElement("article");
  article.setAttribute("aria-label", context.package.displayName);
  const heading = document.createElement("h1");
  heading.textContent = context.package.displayName;
  visuallyHidden(heading);

  const controls = document.createElement("div");
  const palette = labelledSelect("palette", "Palette", palettes);
  const algorithm = labelledSelect("pattern", "Pattern", algorithms);
  const generate = document.createElement("button");
  generate.type = "button";
  generate.textContent = "Generate";
  const save = document.createElement("button");
  save.type = "button";
  save.textContent = "Save";
  controls.append(palette.label, algorithm.label, generate, save);

  const requestError = document.createElement("p");
  requestError.setAttribute("role", "alert");
  requestError.hidden = true;
  const status = document.createElement("p");
  const artwork = document.createElement("div");
  const savedHeading = document.createElement("h2");
  savedHeading.textContent = "Saved art";
  visuallyHidden(savedHeading);
  const savedList = document.createElement("ul");
  savedList.setAttribute("aria-label", "Saved artwork");

  article.append(heading, controls, requestError, status, artwork, savedHeading, savedList);
  context.root.append(article);

  let savedPieces: SavedPiece[] = [];
  let busy = false;
  let removed = false;

  const currentRecipe = (): Recipe => ({
    algorithm: algorithm.select.value as Algorithm,
    palette: palette.select.value as Palette,
  });
  const chooseRecipe = (recipe: Recipe): void => {
    algorithm.select.value = recipe.algorithm;
    palette.select.value = recipe.palette;
  };
  const showPiece = (piece: Piece, labelPrefix = "Artwork"): void => {
    chooseRecipe(piece);
    artwork.replaceChildren(createGrid(piece, labelPrefix));
    status.textContent = `${patternLabel(piece.algorithm)} · ${paletteLabel(piece.palette)}`;
  };
  const renderSaved = (): void => {
    savedList.replaceChildren();
    for (const piece of savedPieces) {
      const item = document.createElement("li");
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = `${patternLabel(piece.algorithm)} · ${paletteLabel(piece.palette)}`;
      button.setAttribute("aria-label", `Show saved artwork ${piece.id}`);
      button.addEventListener("click", () => showPiece(piece, "Saved artwork"));
      item.append(button);
      savedList.append(item);
    }
  };
  const reportError = (operation: string): void => {
    requestError.hidden = false;
    requestError.textContent = `Request error: ${operation}`;
  };
  const clearError = (): void => {
    requestError.hidden = true;
    requestError.textContent = "";
  };
  const setBusy = (value: boolean): void => {
    busy = value;
    generate.disabled = value;
    save.disabled = value;
  };

  try {
    const documentValue = await context.client.request<SavedDocument>("emojart.read", {});
    savedPieces = [...documentValue.pieces];
    renderSaved();
  } catch {
    reportError("emojart.read");
  }

  chooseRecipe({ algorithm: algorithms[0][0], palette: palettes[0][0] });
  try {
    const draft = await context.client.request<Piece>("emojart.generate", currentRecipe());
    showPiece(draft, "Draft artwork");
  } catch {
    reportError("emojart.generate");
  }

  generate.addEventListener("click", () => {
    if (busy) return;
    void runRequest("emojart.generate", async () => {
      const draft = await context.client.request<Piece>("emojart.generate", currentRecipe());
      showPiece(draft, "Draft artwork");
    });
  });
  save.addEventListener("click", () => {
    if (busy) return;
    void runRequest("emojart.save", async () => {
      const piece = await context.client.request<SavedPiece>("emojart.save", currentRecipe());
      savedPieces = [...savedPieces, piece];
      renderSaved();
      showPiece(piece, "Saved artwork");
    });
  });

  async function runRequest(operation: string, request: () => Promise<void>): Promise<void> {
    clearError();
    setBusy(true);
    try {
      await request();
    } catch {
      reportError(operation);
    } finally {
      setBusy(false);
    }
  }

  return () => {
    if (removed) return;
    removed = true;
    article.remove();
  };
}

function labelledSelect<T extends string>(
  id: string,
  text: string,
  options: readonly (readonly [T, string])[],
): { label: HTMLLabelElement; select: HTMLSelectElement } {
  const select = document.createElement("select");
  select.id = id;
  select.setAttribute("aria-label", text);
  for (const [value, optionText] of options) {
    const option = document.createElement("option");
    option.value = value;
    option.textContent = optionText;
    select.append(option);
  }
  select.value = options[0][0];
  const label = document.createElement("label");
  label.htmlFor = id;
  const accessibleText = document.createElement("span");
  accessibleText.textContent = text;
  visuallyHidden(accessibleText);
  label.append(accessibleText, select);
  return { label, select };
}

function visuallyHidden(element: HTMLElement): void {
  element.style.position = "absolute";
  element.style.width = "1px";
  element.style.height = "1px";
  element.style.padding = "0";
  element.style.margin = "-1px";
  element.style.overflow = "hidden";
  element.style.clip = "rect(0, 0, 0, 0)";
  element.style.whiteSpace = "nowrap";
  element.style.border = "0";
}

function createGrid(piece: Piece, labelPrefix: string): HTMLDivElement {
  const grid = document.createElement("div");
  grid.setAttribute("role", "img");
  grid.setAttribute(
    "aria-label",
    `${labelPrefix}: ${patternLabel(piece.algorithm)} pattern in ${paletteLabel(piece.palette)} palette`,
  );
  grid.style.display = "grid";
  grid.style.gridTemplateColumns = "repeat(16, 1.5rem)";
  grid.style.gridTemplateRows = "repeat(12, 1.5rem)";
  for (const cell of piece.cells) {
    const element = document.createElement("span");
    element.textContent = cell;
    element.setAttribute("aria-hidden", "true");
    grid.append(element);
  }
  return grid;
}

function patternLabel(value: Algorithm): string {
  return algorithms.find(([id]) => id === value)?.[1] ?? value;
}

function paletteLabel(value: Palette): string {
  return palettes.find(([id]) => id === value)?.[1] ?? value;
}
