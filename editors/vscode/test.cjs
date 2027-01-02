// Exercise the grammar with the same TextMate engine used by VS Code.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const textmate = require("vscode-textmate");
const onig = require("vscode-oniguruma");
const manifest = require("./package.json");
const config = require("./language-configuration.json");

async function verify() {
  const wasm = fs.readFileSync(require.resolve("vscode-oniguruma/release/onig.wasm"));
  await onig.loadWASM(wasm.buffer.slice(wasm.byteOffset, wasm.byteOffset + wasm.byteLength));
  const spec = manifest.contributes.grammars[0];
  const file = path.resolve(__dirname, spec.path);
  const registry = new textmate.Registry({
    onigLib: Promise.resolve(onig),
    loadGrammar: async (scope) => scope === spec.scopeName
      ? textmate.parseRawGrammar(fs.readFileSync(file, "utf8"), file)
      : null,
  });
  const grammar = await registry.loadGrammar("source.byg");
  const check = (line, word, expected) => {
    const index = line.indexOf(word);
    assert.ok(index >= 0);
    const token = grammar.tokenizeLine(line).tokens.find(
      ({ startIndex, endIndex }) => startIndex <= index && index < endIndex,
    );
    assert.equal(token.scopes.at(-1), expected + ".byg", word);
  };
  check("function price(change total as Integer) returns Integer", "price", "entity.name.function");
  const admission = "admit Ticket from tickets once using decide";
  check(admission, "admit", "keyword.control");
  check(admission, "tickets", "entity.name.namespace");
  check(admission, "once", "storage.modifier");
  check(admission, "decide", "entity.name.function.call");
  check("let once = true", "once", "variable.other");
  check("set totals[0] = 42", "42", "constant.numeric.integer");
  check("set rows[i].seats[j].price = 42", "price", "variable.other.property");
  check("for index, ticket in tickets", "index", "variable.other.constant.loop");
  check("for index, ticket in tickets", "ticket", "variable.other.constant.loop");
  check("for ticket in tickets", "ticket", "variable.other.constant.loop");
  check('return join(["A", "B"])', "join", "support.function");
  check("needs clock", "needs", "storage.modifier");
  check("return unix_seconds()", "unix_seconds", "support.function");
  check("return read_input()", "read_input", "support.function");
  check("let names = List<Text>()", "List", "support.type");
  check("variable labels = empty list of Text", "empty list", "support.type");
  check("function names() returns List of Text", "of", "storage.modifier");
  check("items as Array of Ticket length 2", "length", "storage.modifier");
  check("    add label to labels", "add", "keyword.control");
  check("    add label to labels", "to", "keyword.control");
  check("    if count(items) is at least 2", "is at least", "keyword.operator");
  check("    if value does not equal 0", "does not equal", "keyword.operator");
  check("    if value is above 0", "is above", "keyword.operator");
  check("let empty = 0", "empty", "variable.other");
  check("let equals = 2", "equals", "variable.other");
  check("if cost equals 2", "equals", "keyword.operator");
  check("let list = empty list of Text", "Text", "support.type");
  check("return equals(3)", "equals", "entity.name.function.call");
  check("remaining is held minus 1", "remaining", "variable.other.constant");
  check("remaining is held minus 1", "is", "keyword.operator.assignment");
  check("remaining is held minus 1", "minus", "keyword.operator");
  check("    variable held is 3", "held", "variable.other");
  check("    decrease ticket.held by 1", "decrease", "keyword.control");
  check("    increase total by 3", "by", "keyword.operator");
  check("    return amount divided by 3", "divided by", "keyword.operator");
  check("    return times(3)", "times", "entity.name.function.call");
  check("return append(names, name)", "append", "support.function");
  check("use standard.text", "standard.text", "entity.name.namespace");
  check("match attempt charge(take account)", "take", "storage.modifier");
  check('return "A # B" # note', "# B", "string.quoted.double");
  check('return "A # B" # note', "# note", "comment.line.number-sign");
  check('return "a\\n"', "\\n", "constant.character.escape");
  check("require n > 0 otherwise InvalidInput", "otherwise", "keyword.control");
  check("return slice(text, 0, 2)", "slice", "support.function");
  check("return byte_at(text, 0) != 0", "!=", "keyword.operator");
  const indent = new RegExp(config.indentationRules.increaseIndentPattern);
  assert.ok(indent.test("    match attempt reserve(1)"));
  assert.ok(indent.test("    for index, ticket in tickets"));
  assert.ok(indent.test("        Success(value)"));
  assert.ok(!indent.test("        return Success(value)"));
  assert.ok(new RegExp(config.indentationRules.decreaseIndentPattern).test("    else"));
  assert.ok(manifest.contributes.languages[0].extensions.includes(".byg"));
  registry.dispose();
  console.log("Byg highlighting and indentation passed");
}

verify().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
