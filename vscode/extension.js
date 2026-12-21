'use strict';

const fs = require('fs');
const path = require('path');
const vscode = require('vscode');
const { LspClient } = require('./src/lspClient');

const LANGUAGE_ID = 'noor';

/** @type {LspClient | null} */
let client = null;
/** @type {vscode.OutputChannel | null} */
let outputChannel = null;
/** @type {vscode.DiagnosticCollection | null} */
let diagnostics = null;
/** @type {vscode.StatusBarItem | null} */
let statusBar = null;
/** @type {Map<string, { timer: NodeJS.Timeout, text: string, version: number }>} */
const pendingChanges = new Map();

function resolveServerBinary() {
  const cfg = vscode.workspace.getConfiguration('noor');
  const configured = (cfg.get('server.path') || '').trim();
  if (configured) return configured;

  // Prefer a locally built binary inside the workspace when developing Noor itself.
  const folders = vscode.workspace.workspaceFolders || [];
  const exeName = process.platform === 'win32' ? 'noor.exe' : 'noor';
  for (const folder of folders) {
    const releaseBin = path.join(folder.uri.fsPath, 'target', 'release', exeName);
    if (fs.existsSync(releaseBin)) return releaseBin;
    const debugBin = path.join(folder.uri.fsPath, 'target', 'debug', exeName);
    if (fs.existsSync(debugBin)) return debugBin;
  }
  return 'noor';
}

function resolveStdlibDir() {
  const cfg = vscode.workspace.getConfiguration('noor');
  const configured = (cfg.get('server.stdlib') || '').trim();
  if (configured) return configured;

  const folders = vscode.workspace.workspaceFolders || [];
  for (const folder of folders) {
    const stdDir = path.join(folder.uri.fsPath, 'std');
    if (fs.existsSync(stdDir) && fs.statSync(stdDir).isDirectory()) {
      return stdDir;
    }
  }
  return '';
}

function toLspPosition(pos) {
  return { line: pos.line, character: pos.character };
}

function fromLspPosition(pos) {
  return new vscode.Position(
    Math.max(0, Number(pos && pos.line) || 0),
    Math.max(0, Number(pos && pos.character) || 0)
  );
}

function fromLspRange(range) {
  if (!range || !range.start || !range.end) {
    return new vscode.Range(0, 0, 0, 0);
  }
  return new vscode.Range(fromLspPosition(range.start), fromLspPosition(range.end));
}

function mapDiagnosticSeverity(sev) {
  switch (sev) {
    case 1:
      return vscode.DiagnosticSeverity.Error;
    case 2:
      return vscode.DiagnosticSeverity.Warning;
    case 3:
      return vscode.DiagnosticSeverity.Information;
    case 4:
      return vscode.DiagnosticSeverity.Hint;
    default:
      return vscode.DiagnosticSeverity.Error;
  }
}

function mapCompletionKind(kind) {
  const table = {
    1: vscode.CompletionItemKind.Text,
    2: vscode.CompletionItemKind.Method,
    3: vscode.CompletionItemKind.Function,
    4: vscode.CompletionItemKind.Constructor,
    5: vscode.CompletionItemKind.Field,
    6: vscode.CompletionItemKind.Variable,
    7: vscode.CompletionItemKind.Class,
    8: vscode.CompletionItemKind.Interface,
    9: vscode.CompletionItemKind.Module,
    10: vscode.CompletionItemKind.Property,
    12: vscode.CompletionItemKind.Value,
    13: vscode.CompletionItemKind.Enum,
    14: vscode.CompletionItemKind.Keyword,
    15: vscode.CompletionItemKind.Snippet,
    20: vscode.CompletionItemKind.EnumMember,
    21: vscode.CompletionItemKind.Constant,
    22: vscode.CompletionItemKind.Struct,
    25: vscode.CompletionItemKind.TypeParameter,
  };
  return table[kind] ?? vscode.CompletionItemKind.Text;
}

function mapSymbolKind(kind) {
  const table = {
    2: vscode.SymbolKind.Module,
    5: vscode.SymbolKind.Class,
    6: vscode.SymbolKind.Method,
    7: vscode.SymbolKind.Property,
    8: vscode.SymbolKind.Field,
    9: vscode.SymbolKind.Constructor,
    10: vscode.SymbolKind.Enum,
    11: vscode.SymbolKind.Interface,
    12: vscode.SymbolKind.Function,
    13: vscode.SymbolKind.Variable,
    14: vscode.SymbolKind.Constant,
    22: vscode.SymbolKind.EnumMember,
    23: vscode.SymbolKind.Struct,
  };
  return table[kind] ?? vscode.SymbolKind.Function;
}

function flushPendingChange(uriStr) {
  const pending = pendingChanges.get(uriStr);
  if (!pending) return;
  clearTimeout(pending.timer);
  pendingChanges.delete(uriStr);
  if (client && client.initialized) {
    client.sendNotification('textDocument/didChange', {
      textDocument: { uri: uriStr, version: pending.version },
      contentChanges: [{ text: pending.text }],
    });
  }
}

function flushAllPendingChanges() {
  for (const uriStr of Array.from(pendingChanges.keys())) {
    flushPendingChange(uriStr);
  }
}

function notifyDidOpen(doc) {
  if (!client || !client.initialized || doc.languageId !== LANGUAGE_ID) return;
  client.sendNotification('textDocument/didOpen', {
    textDocument: {
      uri: doc.uri.toString(),
      languageId: LANGUAGE_ID,
      version: doc.version,
      text: doc.getText(),
    },
  });
}

function setStatus(state, tooltip) {
  if (!statusBar) return;
  if (state === 'ready') {
    statusBar.text = '$(check) Noor LSP';
    statusBar.tooltip = tooltip || 'Noor Language Server is running (click to restart)';
  } else if (state === 'starting') {
    statusBar.text = '$(sync~spin) Noor LSP';
    statusBar.tooltip = 'Starting Noor Language Server...';
  } else if (state === 'disabled') {
    statusBar.text = '$(circle-slash) Noor LSP';
    statusBar.tooltip = 'Noor Language Server is disabled in settings';
  } else {
    statusBar.text = '$(warning) Noor LSP';
    statusBar.tooltip = tooltip || 'Noor Language Server unavailable (click to retry)';
  }
  statusBar.show();
}

async function startServer() {
  const cfg = vscode.workspace.getConfiguration('noor');
  if (!cfg.get('server.enabled', true)) {
    setStatus('disabled');
    return;
  }

  await stopServer();
  setStatus('starting');

  const command = resolveServerBinary();
  const args = ['lsp'];
  const stdlib = resolveStdlibDir();
  if (stdlib) {
    args.push('--stdlib', stdlib);
  }

  const folders = vscode.workspace.workspaceFolders || [];
  const cwd = folders.length > 0 ? folders[0].uri.fsPath : undefined;
  const rootUri = folders.length > 0 ? folders[0].uri.toString() : null;
  const trace = cfg.get('trace.server', 'off') !== 'off';

  const nextClient = new LspClient({
    command,
    args,
    cwd,
    trace,
    onLog: (line) => outputChannel && outputChannel.appendLine(line),
  });

  nextClient.onNotification('textDocument/publishDiagnostics', (params) => {
    if (!diagnostics || !params || !params.uri) return;
    const uri = vscode.Uri.parse(params.uri);
    const items = (params.diagnostics || []).map((d) => {
      const diag = new vscode.Diagnostic(
        fromLspRange(d.range),
        d.message || 'Diagnostic',
        mapDiagnosticSeverity(d.severity)
      );
      if (d.code !== undefined && d.code !== null) {
        diag.code = d.code;
      }
      diag.source = d.source || 'noor';
      return diag;
    });
    diagnostics.set(uri, items);
  });

  nextClient.on('exit', ({ expected, code }) => {
    if (!expected) {
      setStatus('error', `Noor LSP exited unexpectedly (code=${code}). Click to restart.`);
    }
  });

  try {
    client = nextClient;
    const initResult = await nextClient.start({ rootUri });
    const version = (initResult && initResult.serverInfo && initResult.serverInfo.version) || '';
    setStatus('ready', `Noor LSP ${version} (${command}) — click to restart`);

    // Sync all currently open .noor documents.
    for (const doc of vscode.workspace.textDocuments) {
      if (doc.languageId === LANGUAGE_ID) {
        notifyDidOpen(doc);
      }
    }
  } catch (err) {
    client = null;
    const msg = err && err.message ? err.message : String(err);
    outputChannel && outputChannel.appendLine(`[noor-lsp] failed to start: ${msg}`);
    setStatus('error', `Failed to start '${command} lsp': ${msg}`);
    if (err && err.code === 'ENOENT') {
      vscode.window.showWarningMessage(
        `Noor Language Server binary '${command}' not found. Install 'noor' on PATH or set 'noor.server.path'.`
      );
    }
  }
}

async function stopServer() {
  for (const [, entry] of pendingChanges) {
    clearTimeout(entry.timer);
  }
  pendingChanges.clear();
  if (client) {
    const old = client;
    client = null;
    await old.stop();
  }
  if (diagnostics) {
    diagnostics.clear();
  }
}

async function requestWithSync(doc, method, params) {
  if (!client || !client.initialized) return null;
  flushPendingChange(doc.uri.toString());
  try {
    return await client.sendRequest(method, params);
  } catch (err) {
    outputChannel && outputChannel.appendLine(`[noor-lsp] ${method} error: ${err.message}`);
    return null;
  }
}

/**
 * @param {vscode.ExtensionContext} context
 */
function activate(context) {
  outputChannel = vscode.window.createOutputChannel('Noor Language Server');
  diagnostics = vscode.languages.createDiagnosticCollection(LANGUAGE_ID);
  statusBar = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Right, 100);
  statusBar.command = 'noor.restartServer';

  context.subscriptions.push(outputChannel, diagnostics, statusBar);

  context.subscriptions.push(
    vscode.commands.registerCommand('noor.restartServer', async () => {
      outputChannel.appendLine('[noor-lsp] restarting language server...');
      await startServer();
    })
  );

  // Document synchronization
  context.subscriptions.push(
    vscode.workspace.onDidOpenTextDocument((doc) => notifyDidOpen(doc)),
    vscode.workspace.onDidChangeTextDocument((e) => {
      const doc = e.document;
      if (!client || !client.initialized || doc.languageId !== LANGUAGE_ID) return;
      const uriStr = doc.uri.toString();
      const prev = pendingChanges.get(uriStr);
      if (prev) clearTimeout(prev.timer);
      const timer = setTimeout(() => flushPendingChange(uriStr), 120);
      pendingChanges.set(uriStr, { timer, text: doc.getText(), version: doc.version });
    }),
    vscode.workspace.onDidSaveTextDocument((doc) => {
      if (!client || !client.initialized || doc.languageId !== LANGUAGE_ID) return;
      flushPendingChange(doc.uri.toString());
      client.sendNotification('textDocument/didSave', {
        textDocument: { uri: doc.uri.toString() },
        text: doc.getText(),
      });
    }),
    vscode.workspace.onDidCloseTextDocument((doc) => {
      if (doc.languageId !== LANGUAGE_ID) return;
      const uriStr = doc.uri.toString();
      const prev = pendingChanges.get(uriStr);
      if (prev) {
        clearTimeout(prev.timer);
        pendingChanges.delete(uriStr);
      }
      if (client && client.initialized) {
        client.sendNotification('textDocument/didClose', {
          textDocument: { uri: uriStr },
        });
      }
      diagnostics.delete(doc.uri);
    }),
    vscode.workspace.onDidChangeConfiguration((e) => {
      if (e.affectsConfiguration('noor.server') || e.affectsConfiguration('noor.trace')) {
        startServer();
      }
    })
  );

  const selector = { language: LANGUAGE_ID, scheme: 'file' };

  // 1. Hover
  context.subscriptions.push(
    vscode.languages.registerHoverProvider(selector, {
      async provideHover(doc, position) {
        const res = await requestWithSync(doc, 'textDocument/hover', {
          textDocument: { uri: doc.uri.toString() },
          position: toLspPosition(position),
        });
        if (!res || !res.contents) return null;
        const text = typeof res.contents === 'string' ? res.contents : res.contents.value || '';
        if (!text) return null;
        const md = new vscode.MarkdownString(text);
        md.isTrusted = false;
        return new vscode.Hover(md, res.range ? fromLspRange(res.range) : undefined);
      },
    })
  );

  // 2. Go to Definition
  context.subscriptions.push(
    vscode.languages.registerDefinitionProvider(selector, {
      async provideDefinition(doc, position) {
        const res = await requestWithSync(doc, 'textDocument/definition', {
          textDocument: { uri: doc.uri.toString() },
          position: toLspPosition(position),
        });
        if (!res) return null;
        const list = Array.isArray(res) ? res : [res];
        return list
          .filter((loc) => loc && loc.uri)
          .map((loc) => new vscode.Location(vscode.Uri.parse(loc.uri), fromLspRange(loc.range)));
      },
    })
  );

  // 3. Completion
  context.subscriptions.push(
    vscode.languages.registerCompletionItemProvider(
      selector,
      {
        async provideCompletionItems(doc, position) {
          const res = await requestWithSync(doc, 'textDocument/completion', {
            textDocument: { uri: doc.uri.toString() },
            position: toLspPosition(position),
          });
          if (!res) return [];
          const rawItems = Array.isArray(res) ? res : res.items || [];
          return rawItems.map((it) => {
            const item = new vscode.CompletionItem(it.label, mapCompletionKind(it.kind));
            if (it.detail) item.detail = it.detail;
            if (it.documentation) {
              item.documentation =
                typeof it.documentation === 'string'
                  ? it.documentation
                  : new vscode.MarkdownString(it.documentation.value || '');
            }
            if (it.insertText) item.insertText = it.insertText;
            return item;
          });
        },
      },
      '.',
      '/',
      '"'
    )
  );

  // 4. Signature Help
  context.subscriptions.push(
    vscode.languages.registerSignatureHelpProvider(
      selector,
      {
        async provideSignatureHelp(doc, position) {
          const res = await requestWithSync(doc, 'textDocument/signatureHelp', {
            textDocument: { uri: doc.uri.toString() },
            position: toLspPosition(position),
          });
          if (!res || !Array.isArray(res.signatures) || res.signatures.length === 0) {
            return null;
          }
          const help = new vscode.SignatureHelp();
          help.activeSignature = Number(res.activeSignature) || 0;
          help.activeParameter = Number(res.activeParameter) || 0;
          help.signatures = res.signatures.map((sig) => {
            const info = new vscode.SignatureInformation(
              sig.label,
              sig.documentation
                ? typeof sig.documentation === 'string'
                  ? sig.documentation
                  : new vscode.MarkdownString(sig.documentation.value || '')
                : undefined
            );
            if (Array.isArray(sig.parameters)) {
              info.parameters = sig.parameters.map(
                (p) => new vscode.ParameterInformation(p.label, p.documentation)
              );
            }
            return info;
          });
          return help;
        },
      },
      '(',
      ','
    )
  );

  // 5. References
  context.subscriptions.push(
    vscode.languages.registerReferenceProvider(selector, {
      async provideReferences(doc, position, refContext) {
        const res = await requestWithSync(doc, 'textDocument/references', {
          textDocument: { uri: doc.uri.toString() },
          position: toLspPosition(position),
          context: { includeDeclaration: Boolean(refContext && refContext.includeDeclaration) },
        });
        if (!Array.isArray(res)) return [];
        return res
          .filter((loc) => loc && loc.uri)
          .map((loc) => new vscode.Location(vscode.Uri.parse(loc.uri), fromLspRange(loc.range)));
      },
    })
  );

  // 6. Rename
  context.subscriptions.push(
    vscode.languages.registerRenameProvider(selector, {
      async provideRenameEdits(doc, position, newName) {
        const res = await requestWithSync(doc, 'textDocument/rename', {
          textDocument: { uri: doc.uri.toString() },
          position: toLspPosition(position),
          newName,
        });
        if (!res || !res.changes) return null;
        const edit = new vscode.WorkspaceEdit();
        for (const [uriStr, textEdits] of Object.entries(res.changes)) {
          const uri = vscode.Uri.parse(uriStr);
          for (const te of textEdits || []) {
            edit.replace(uri, fromLspRange(te.range), te.newText);
          }
        }
        return edit;
      },
    })
  );

  // 7. Document Symbols (Outline)
  context.subscriptions.push(
    vscode.languages.registerDocumentSymbolProvider(selector, {
      async provideDocumentSymbols(doc) {
        const res = await requestWithSync(doc, 'textDocument/documentSymbol', {
          textDocument: { uri: doc.uri.toString() },
        });
        if (!Array.isArray(res)) return [];
        return res.map((sym) => {
          const range = fromLspRange(sym.range || (sym.location && sym.location.range));
          const selRange = fromLspRange(
            sym.selectionRange || sym.range || (sym.location && sym.location.range)
          );
          return new vscode.DocumentSymbol(
            sym.name || '',
            sym.detail || '',
            mapSymbolKind(sym.kind),
            range,
            selRange
          );
        });
      },
    })
  );

  // 8. Document Formatting (`noor fmt`)
  context.subscriptions.push(
    vscode.languages.registerDocumentFormattingEditProvider(selector, {
      async provideDocumentFormattingEdits(doc, options) {
        const res = await requestWithSync(doc, 'textDocument/formatting', {
          textDocument: { uri: doc.uri.toString() },
          options: {
            tabSize: options.tabSize,
            insertSpaces: options.insertSpaces,
          },
        });
        if (!Array.isArray(res)) return [];
        return res.map((te) => vscode.TextEdit.replace(fromLspRange(te.range), te.newText));
      },
    })
  );

  // 9. Code Actions (Quick Fixes)
  context.subscriptions.push(
    vscode.languages.registerCodeActionsProvider(
      selector,
      {
        async provideCodeActions(doc, range, actionContext) {
          const lspDiags = (actionContext.diagnostics || []).map((d) => ({
            range: {
              start: toLspPosition(d.range.start),
              end: toLspPosition(d.range.end),
            },
            message: d.message,
            code: d.code ? String(d.code) : undefined,
          }));
          const res = await requestWithSync(doc, 'textDocument/codeAction', {
            textDocument: { uri: doc.uri.toString() },
            range: {
              start: toLspPosition(range.start),
              end: toLspPosition(range.end),
            },
            context: { diagnostics: lspDiags },
          });
          if (!Array.isArray(res)) return [];
          return res.map((a) => {
            const action = new vscode.CodeAction(
              a.title || 'Quick Fix',
              vscode.CodeActionKind.QuickFix
            );
            if (a.edit && a.edit.changes) {
              const wsEdit = new vscode.WorkspaceEdit();
              for (const [uriStr, textEdits] of Object.entries(a.edit.changes)) {
                const uri = vscode.Uri.parse(uriStr);
                for (const te of textEdits || []) {
                  wsEdit.replace(uri, fromLspRange(te.range), te.newText);
                }
              }
              action.edit = wsEdit;
            }
            return action;
          });
        },
      },
      { providedCodeActionKinds: [vscode.CodeActionKind.QuickFix] }
    )
  );

  startServer();
}

async function deactivate() {
  flushAllPendingChanges();
  await stopServer();
}

module.exports = { activate, deactivate };
