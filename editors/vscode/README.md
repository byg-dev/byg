# Byg syntax support

Open this directory as a VS Code extension development folder and launch an Extension Development Host, or run the following command at the repository root with the VS Code CLI.

```sh
code --extensionDevelopmentPath="$PWD/editors/vscode" "$PWD/examples/availability.byg"
```

The extension contributes a TextMate grammar, line comments, matching brackets and four-space indentation. It runs no extension code. Use `byg check` for semantic diagnostics.

To run the grammar tests with Node.js in a disposable dependency directory, start from this folder.

```sh
deps=$(mktemp -d)
npm install --prefix "$deps" --ignore-scripts --no-save vscode-textmate@9.2.0 vscode-oniguruma@2.0.1
NODE_PATH="$deps/node_modules" node test.cjs
```

The grammar is available for editor use. GitHub Linguist recognition remains a separate adoption milestone.
