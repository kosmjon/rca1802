# Assembly Outline, GoTo, References & Hover (`asm-outline`)

A lightweight VS Code / Kiro IDE extension that adds Outline navigation, scoped Go to Definition, Find All References, and comment-aware hover tooltips for generic assembly language files (`.asm` and `.m18`).

## Supported Files

* `*.asm`
* `*.m18`

---

## Features

### 1. Document Outline & Breadcrumbs (`Ctrl+Shift+O`)
Populates the native **Outline** view and editor breadcrumbs with a structured symbol tree:
* **Global Labels** (`label:` starting in column 1): Shown as top-level **Function** symbols.
* **Local Labels** (`.label:` starting in column 1): Nested hierarchically as **Field** symbols underneath the preceding global label.
* **Constants & Macros**: Shown as **Constant** symbols alongside their assigned values.

### 2. Scoped Go to Definition (`F12`)
* **Local Labels (`.loop`)**: Resolves strictly within the scope of the enclosing global label block, avoiding collisions with identically named local labels in other routines.
* **Global Labels & Constants**: Searches the active file first, then automatically scans all `.asm` and `.m18` files across the workspace.

### 3. Find All References (`Shift+F12`)
* Finds all occurrences of a label or constant while ignoring matches inside comments (`;`, `//`) and string literals (`'...'`, `"..."`).
* **Local Labels**: Searches only within the enclosing global label's scope.
* **Global Labels & Constants**: Searches across all `.asm` and `.m18` files in the workspace.

### 4. Comment-Aware Hover Tooltips
Hovering over any label or constant reference displays:
* Its exact definition line with assembly syntax formatting.
* Any contiguous comment block (`;`, `//`, or `*`) immediately preceding the definition.
* The relative file path and line number where it is defined.

---

## Recognized Syntax Rules

| Symbol Type | Syntax Pattern | Example |
| :--- | :--- | :--- |
| **Global Label** | Column-1 identifier ending with `:` | `INIT_UART:` |
| **Local Label** | Column-1 identifier starting with `.` and ending with `:` | `.wait_tx:` |
| **EQU Constant** | Column-1 `NAME EQU value` (case-insensitive) | `UART_PORT EQU $04` |
| **Assignment Constant** | Column-1 `NAME = value` | `BUFFER_LEN = 64` |
| **Preprocessor Define** | Column-1 `#define NAME value` (case-insensitive) | `#define MAX_RETRY 3` |

*Valid identifier characters: `A-Z`, `a-z`, `0-9`, `_`, `.`, `$` (must not start with a digit).*

---

## Building & Installing from Source

1. Place `package.json`, `extension.js`, and `README.md` in a project directory (e.g., `asm-outline/`).
2. Package the extension into a `.vsix` file:
   ```bash
   npx --yes @vscode/vsce package --allow-missing-repository
   ```
3. In Kiro or VS Code, open the **Extensions** sidebar (`Ctrl+Shift+X`), click the **`...`** menu at the top right, and select **Install from VSIX...**.
4. Select the generated `asm-outline-0.0.3.vsix` file and reload the window if prompted.
