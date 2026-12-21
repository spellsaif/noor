# Noor VS Code Extension

Zero-dependency VS Code extension for the [Noor](https://github.com/spellsaif/noor) programming language.

## Features

- **Built-in Language Server (`noor lsp`)**:
  - Live syntax, type, ownership, and async diagnostics
  - Cross-module Go-to-Definition & Hover (`import "std/..."`, `import "./..."`, `alias.member`, named imports, and `import "..."` file jumps)
  - Local variable & parameter Hover / Go-to-Definition
  - Autocomplete (`std/...` modules, `.` member/method completions, and in-scope symbols)
  - Signature Help (`(`, `,`) with active parameter tracking
  - Find All References (token-accurate, ignores comments & string literals)
  - Symbol Rename (`F2`)
  - Document Outline (`documentSymbol`) & Formatting (`noor fmt`)
- **Editor Essentials**: Syntax highlighting, `.noor` light/dark file icons, bracket/comment rules, and snippets.
- **Zero `npm install` required**: Uses Node's built-in stdio JSON-RPC framing directly.

## Configuration

| Setting | Default | Description |
| --- | --- | --- |
| `noor.server.enabled` | `true` | Enable or disable `noor lsp` |
| `noor.server.path` | `""` | Custom path to `noor` binary (auto-detects workspace `target/{release,debug}/noor` or `noor` on `PATH`) |
| `noor.server.stdlib` | `""` | Optional `--stdlib` directory override (auto-detects workspace `std/`) |
| `noor.trace.server` | `"off"` | Set to `"verbose"` to log JSON-RPC traffic in the **Noor Language Server** Output channel |

Use **Command Palette -> `Noor: Restart Language Server`** (or click the **Noor LSP** status bar item) to restart the server.

## Quick Local Test (Extension Development Host)

```bash
code --extensionDevelopmentPath="$(pwd)/vscode" .
```

## Run the LSP Client Integration Test

```bash
cd vscode
npm test
```

## Install Locally (`.vsix`)

```bash
cd vscode
npx --yes @vscode/vsce package
code --install-extension noor-lang-0.2.0.vsix
```
