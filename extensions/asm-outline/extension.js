const vscode = require('vscode');

const FILE_SELECTOR = [{ pattern: '**/*.{asm,m18,lst}' }];
const LABEL_DEF_REGEX = /^(\.?[A-Za-z_$][A-Za-z0-9_.$]*):/;

// Listing files (LINE ADDR CODE SOURCE): the source text starts at this column.
const LST_SOURCE_COL = 26;

// Column where source text starts on each line: 0 for source files, 26 for listings.
function sourceCol(document) {
  return document.uri.path.toLowerCase().endsWith('.lst') ? LST_SOURCE_COL : 0;
}

// Source text of a line, with the listing prefix removed for .lst files.
function sourceText(document, i) {
  return document.lineAt(i).text.substring(sourceCol(document));
}

function parseSymbols(document) {
  const topLevelSymbols = [];
  let currentParent = null;
  const col = sourceCol(document);

  for (let i = 0; i < document.lineCount; i++) {
    const line = document.lineAt(i);
    const match = LABEL_DEF_REGEX.exec(line.text.substring(col));

    if (match) {
      const name = match[1];
      const isLocal = name.startsWith('.');
      const nameRange = new vscode.Range(i, col, i, col + name.length);

      const symbol = new vscode.DocumentSymbol(
        name,
        '',
        isLocal ? vscode.SymbolKind.Field : vscode.SymbolKind.Function,
        line.range,
        nameRange
      );

      if (isLocal && currentParent) {
        currentParent.children.push(symbol);
      } else {
        topLevelSymbols.push(symbol);
        if (!isLocal) {
          currentParent = symbol;
        }
      }
    }
  }

  return topLevelSymbols;
}

function activate(context) {
  const symbolProvider = {
    provideDocumentSymbols(document) {
      return parseSymbols(document);
    }
  };

  const definitionProvider = {
    async provideDefinition(document, position) {
      const wordRange = document.getWordRangeAtPosition(
        position,
        /\.?[A-Za-z_$][A-Za-z0-9_.$]*/
      );
      if (!wordRange) return null;

      const targetName = document.getText(wordRange);
      const isLocal = targetName.startsWith('.');

      // For local labels (.loop), scope search to the enclosing global label block
      if (isLocal) {
        const symbols = parseSymbols(document);
        for (const parent of symbols) {
          const endLine =
            parent.children.length > 0
              ? parent.children[parent.children.length - 1].range.end.line
              : document.lineCount - 1;

          // Check if cursor is inside this parent's scope
          const nextParentIndex = symbols.indexOf(parent) + 1;
          const scopeEnd =
            nextParentIndex < symbols.length
              ? symbols[nextParentIndex].range.start.line - 1
              : document.lineCount - 1;

          if (position.line >= parent.range.start.line && position.line <= scopeEnd) {
            const localMatch = parent.children.find((c) => c.name === targetName);
            if (localMatch) {
              return new vscode.Location(document.uri, localMatch.selectionRange);
            }
          }
        }
      }

      // Search current document first, then all .asm/.m18 files in the workspace
      const escaped = targetName.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
      const exactRegex = new RegExp(`^${escaped}:`);

      for (let i = 0; i < document.lineCount; i++) {
        if (exactRegex.test(sourceText(document, i))) {
          const col = sourceCol(document);
          return new vscode.Location(
            document.uri,
            new vscode.Range(i, col, i, col + targetName.length)
          );
        }
      }

      const files = await vscode.workspace.findFiles('**/*.{asm,m18}');
      for (const uri of files) {
        if (uri.toString() === document.uri.toString()) continue;
        const doc = await vscode.workspace.openTextDocument(uri);
        for (let i = 0; i < doc.lineCount; i++) {
          if (exactRegex.test(doc.lineAt(i).text)) {
            return new vscode.Location(
              uri,
              new vscode.Range(i, 0, i, targetName.length)
            );
          }
        }
      }

      return null;
    }
  };

  context.subscriptions.push(
    vscode.languages.registerDocumentSymbolProvider(FILE_SELECTOR, symbolProvider),
    vscode.languages.registerDefinitionProvider(FILE_SELECTOR, definitionProvider),
    vscode.commands.registerCommand('asmOutline.toggleComment', toggleComment)
  );
}

// Toggle a ';' in column 1 on each selected non-blank line.
function toggleComment() {
  const editor = vscode.window.activeTextEditor;
  if (!editor) return;
  const doc = editor.document;
  const lines = new Set();
  for (const sel of editor.selections) {
    let last = sel.end.line;
    if (last > sel.start.line && sel.end.character === 0) last--;
    for (let l = sel.start.line; l <= last; l++) lines.add(l);
  }
  const targets = [...lines].filter(l => doc.lineAt(l).text.trim() !== '');
  if (targets.length === 0) return;
  const allCommented = targets.every(l => doc.lineAt(l).text.startsWith(';'));
  editor.edit(eb => {
    for (const l of targets) {
      if (allCommented) eb.delete(new vscode.Range(l, 0, l, 1));
      else eb.insert(new vscode.Position(l, 0), ';');
    }
  });
}

module.exports = { activate };
