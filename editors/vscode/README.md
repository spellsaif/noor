# Noor Editor Support

Noor ships with a built-in, zero-dependency Language Server (`noor lsp`) supporting:
- Live syntax, type, ownership, and async diagnostics (`textDocument/publishDiagnostics`)
- Document formatting (`textDocument/formatting`, powered by `noor fmt`)
- Document outline symbols (`textDocument/documentSymbol`)
- Hover docs & signatures (`textDocument/hover`)
- Go to definition (`textDocument/definition`)

## VS Code

1. Copy or symlink `editors/vscode` into `~/.vscode/extensions/noor-lang` for syntax highlighting and bracket/comment configuration.
2. Connect `noor lsp` with any generic LSP client extension (or configure your editor to launch `noor lsp` for `.noor` files).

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
