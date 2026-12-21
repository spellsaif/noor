# Noor Editor Support

Noor ships with a built-in, zero-dependency Language Server (`noor lsp`) supporting:
- Live syntax, type, ownership, and async diagnostics (`textDocument/publishDiagnostics`)
- Document formatting (`textDocument/formatting`, powered by `noor fmt`)
- Document outline symbols (`textDocument/documentSymbol`)
- Cross-module & local Hover (`textDocument/hover`)
- Cross-module & local Go-to-Definition (`textDocument/definition`)
- Autocomplete (`textDocument/completion`)
- Signature Help (`textDocument/signatureHelp`)
- Find All References (`textDocument/references`)
- Symbol Rename (`textDocument/rename`)

## VS Code

Use the full zero-dependency extension in [`vscode/`](../../vscode/README.md), which launches `noor lsp` automatically and wires up all language features alongside syntax highlighting, icons, and snippets:

```bash
code --extensionDevelopmentPath="$(pwd)/vscode" .
```

## Neovim (`nvim-lspconfig` / built-in `vim.lsp.start`)

```lua
vim.api.nvim_create_autocmd("FileType", {
  pattern = "noor",
  callback = function()
    vim.lsp.start({
      name = "noor-lsp",
      cmd = { "noor", "lsp" },
      root_dir = vim.fs.root(0, { "noor.toml", ".git" }),
    })
  end,
})
```

## Helix (`languages.toml`)

```toml
[[language]]
name = "noor"
scope = "source.noor"
file-types = ["noor"]
language-servers = ["noor-lsp"]

[language-server.noor-lsp]
command = "noor"
args = ["lsp"]
```
