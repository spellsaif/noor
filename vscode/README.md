# Noor VS Code Extension

Provides syntax highlighting, `.noor` file icons (`icon-light.png` / `icon-dark.png`), bracket/comment configuration, and snippets for the [Noor](https://github.com/spellsaif/noor) programming language.

## Quick Local Test (Extension Development Host)

```bash
code --extensionDevelopmentPath="$(pwd)/vscode" .
```

## Install Locally (`.vsix`)

Modern VS Code registers extensions via `extensions.json`, so packaging a `.vsix` and installing it is the most reliable method:

```bash
cd vscode
npx --yes @vscode/vsce package
code --install-extension noor-lang-0.1.0.vsix
```
