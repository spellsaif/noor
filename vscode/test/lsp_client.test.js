'use strict';

const assert = require('assert');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { pathToFileURL } = require('url');
const { LspClient } = require('../src/lspClient');

function findNoorBinary() {
  if (process.env.NOOR_BIN && fs.existsSync(process.env.NOOR_BIN)) {
    return process.env.NOOR_BIN;
  }
  const repoRoot = path.resolve(__dirname, '..', '..');
  const exe = process.platform === 'win32' ? 'noor.exe' : 'noor';
  for (const profile of ['release', 'debug']) {
    const candidate = path.join(repoRoot, 'target', profile, exe);
    if (fs.existsSync(candidate)) return candidate;
  }
  return 'noor';
}

async function run() {
  const repoRoot = path.resolve(__dirname, '..', '..');
  const noorBin = findNoorBinary();
  const stdlibDir = path.join(repoRoot, 'std');

  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'noor-vscode-lsp-'));
  const mathPath = path.join(tmpDir, 'math_util.noor');
  const mainPath = path.join(tmpDir, 'main.noor');

  fs.writeFileSync(
    mathPath,
    'fun add_pair(a: Int, b: Int) Int {\n    return a + b;\n}\n',
    'utf8'
  );

  const mainSrc = [
    'import "./math_util.noor";',
    'fun compute(seed: Int) Int {',
    '    let base = 10;',
    '    // seed should not match in comment',
    '    let msg = "seed in string";',
    '    return math_util.add_pair(seed, base);',
    '}',
    'fun main() {',
    '    let x = compute(1);',
    '}',
    '',
  ].join('\n');
  fs.writeFileSync(mainPath, mainSrc, 'utf8');

  const mainUri = pathToFileURL(mainPath).toString();
  const client = new LspClient({
    command: noorBin,
    args: ['lsp', '--stdlib', stdlibDir],
    cwd: tmpDir,
  });

  const diagQueue = [];
  let diagResolver = null;
  client.onNotification('textDocument/publishDiagnostics', (params) => {
    if (diagResolver) {
      const r = diagResolver;
      diagResolver = null;
      r(params);
    } else {
      diagQueue.push(params);
    }
  });

  function nextDiagnostics(timeoutMs = 3000) {
    if (diagQueue.length > 0) return Promise.resolve(diagQueue.shift());
    return new Promise((resolve, reject) => {
      const t = setTimeout(() => reject(new Error('Timed out waiting for diagnostics')), timeoutMs);
      diagResolver = (p) => {
        clearTimeout(t);
        resolve(p);
      };
    });
  }

  try {
    // 1. Initialize & check advertised capabilities
    const init = await client.start({ rootUri: pathToFileURL(tmpDir).toString() });
    assert.ok(init && init.capabilities, 'initialize must return capabilities');
    assert.strictEqual(init.capabilities.hoverProvider, true);
    assert.strictEqual(init.capabilities.definitionProvider, true);
    assert.strictEqual(init.capabilities.referencesProvider, true);
    assert.strictEqual(init.capabilities.renameProvider, true);
    assert.strictEqual(init.capabilities.documentSymbolProvider, true);
    assert.strictEqual(init.capabilities.documentFormattingProvider, true);
    assert.ok(init.capabilities.signatureHelpProvider, 'signatureHelpProvider missing');
    assert.ok(init.capabilities.completionProvider, 'completionProvider missing');

    // 2. didOpen -> clean diagnostics
    client.sendNotification('textDocument/didOpen', {
      textDocument: {
        uri: mainUri,
        languageId: 'noor',
        version: 1,
        text: mainSrc,
      },
    });
    const cleanDiag = await nextDiagnostics();
    assert.strictEqual(cleanDiag.uri, mainUri);
    assert.strictEqual(cleanDiag.diagnostics.length, 0, `expected 0 diagnostics, got ${JSON.stringify(cleanDiag.diagnostics)}`);

    // 3. Cross-module hover on math_util.add_pair
    const hoverMod = await client.sendRequest('textDocument/hover', {
      textDocument: { uri: mainUri },
      position: { line: 5, character: 24 },
    });
    assert.ok(hoverMod && hoverMod.contents && hoverMod.contents.value.includes('add_pair'));
    assert.ok(hoverMod.contents.value.includes('math_util'));

    // 4. Cross-module go-to-definition -> math_util.noor
    const defMod = await client.sendRequest('textDocument/definition', {
      textDocument: { uri: mainUri },
      position: { line: 5, character: 24 },
    });
    const defLoc = Array.isArray(defMod) ? defMod[0] : defMod;
    assert.ok(defLoc && defLoc.uri.endsWith('math_util.noor'), `unexpected def: ${JSON.stringify(defMod)}`);

    // 5. Local variable hover on `base`
    const hoverLocal = await client.sendRequest('textDocument/hover', {
      textDocument: { uri: mainUri },
      position: { line: 5, character: 37 },
    });
    assert.ok(
      hoverLocal && hoverLocal.contents && hoverLocal.contents.value.includes('(local) let base: Int'),
      `unexpected local hover: ${JSON.stringify(hoverLocal)}`
    );

    // 6. Signature help inside math_util.add_pair(seed, |base)
    const sig = await client.sendRequest('textDocument/signatureHelp', {
      textDocument: { uri: mainUri },
      position: { line: 5, character: 36 },
    });
    assert.ok(sig && Array.isArray(sig.signatures) && sig.signatures.length >= 1);
    assert.ok(sig.signatures[0].label.includes('add_pair'));
    assert.strictEqual(sig.activeParameter, 1);

    // 7. References for `seed` (should exclude comment + string)
    const refs = await client.sendRequest('textDocument/references', {
      textDocument: { uri: mainUri },
      position: { line: 1, character: 13 },
      context: { includeDeclaration: true },
    });
    assert.strictEqual(refs.length, 2, `expected 2 refs, got ${JSON.stringify(refs)}`);

    // 8. Rename `seed` -> `init_val`
    const rename = await client.sendRequest('textDocument/rename', {
      textDocument: { uri: mainUri },
      position: { line: 1, character: 13 },
      newName: 'init_val',
    });
    assert.ok(rename && rename.changes && Array.isArray(rename.changes[mainUri]));
    assert.strictEqual(rename.changes[mainUri].length, 2);
    assert.ok(rename.changes[mainUri].every((e) => e.newText === 'init_val'));

    // 9. Document symbols
    const symbols = await client.sendRequest('textDocument/documentSymbol', {
      textDocument: { uri: mainUri },
    });
    assert.ok(Array.isArray(symbols) && symbols.some((s) => s.name === 'compute'));

    // 10. Formatting
    const edits = await client.sendRequest('textDocument/formatting', {
      textDocument: { uri: mainUri },
      options: { tabSize: 4, insertSpaces: true },
    });
    assert.ok(Array.isArray(edits));

    // 11. didChange with a misspelled variable -> publishes E0201 + 'did you mean' + Quick Fix codeAction
    const typoSrc = 'fun main() {\n    let counter = 42;\n    let x = countr;\n}\n';
    client.sendNotification('textDocument/didChange', {
      textDocument: { uri: mainUri, version: 2 },
      contentChanges: [{ text: typoSrc }],
    });
    const errDiag = await nextDiagnostics();
    assert.ok(errDiag.diagnostics.length >= 1, `expected >= 1 diagnostic, got ${JSON.stringify(errDiag)}`);
    assert.strictEqual(errDiag.diagnostics[0].code, 'E0201');
    assert.ok(
      errDiag.diagnostics[0].message.includes("did you mean 'counter'?"),
      `expected fuzzy suggestion, got ${errDiag.diagnostics[0].message}`
    );

    // 12. textDocument/codeAction -> returns quick fix replacing 'countr' with 'counter'
    assert.strictEqual(init.capabilities.codeActionProvider, true);
    const actions = await client.sendRequest('textDocument/codeAction', {
      textDocument: { uri: mainUri },
      range: errDiag.diagnostics[0].range,
      context: { diagnostics: errDiag.diagnostics },
    });
    assert.ok(Array.isArray(actions) && actions.length >= 1, `expected quickfix, got ${JSON.stringify(actions)}`);
    assert.strictEqual(actions[0].title, "Replace with 'counter'");
    assert.strictEqual(actions[0].edit.changes[mainUri][0].newText, 'counter');

    // 13. Multi-error reporting across multiple functions in one pass
    const multiErrSrc = [
      'fun f1(total: Int) Int {',
      '    return totl;',
      '}',
      'fun f2() Int {',
      '    return "bad";',
      '}',
      'fun main() {',
      '    let ok = 1;',
      '}',
      '',
    ].join('\n');
    client.sendNotification('textDocument/didChange', {
      textDocument: { uri: mainUri, version: 3 },
      contentChanges: [{ text: multiErrSrc }],
    });
    const multiDiag = await nextDiagnostics();
    assert.strictEqual(
      multiDiag.diagnostics.length,
      2,
      `expected 2 diagnostics in one pass, got ${JSON.stringify(multiDiag)}`
    );

    await client.stop();
    console.log('PASS: all 13 VS Code LSP client end-to-end checks succeeded.');
  } finally {
    await client.stop().catch(() => {});
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
}

run().catch((err) => {
  console.error('FAIL:', err);
  process.exit(1);
});
