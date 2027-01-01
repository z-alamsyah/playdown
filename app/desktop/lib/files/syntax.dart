// Colours of code by the type of a file: the phone's code colours for the
// scopes of highlight.js.

import 'package:flutter/widgets.dart';
import 'package:re_editor/re_editor.dart';
import 'package:re_highlight/languages/bash.dart';
import 'package:re_highlight/languages/css.dart';
import 'package:re_highlight/languages/dart.dart';
import 'package:re_highlight/languages/go.dart';
import 'package:re_highlight/languages/ini.dart';
import 'package:re_highlight/languages/java.dart';
import 'package:re_highlight/languages/javascript.dart';
import 'package:re_highlight/languages/json.dart';
import 'package:re_highlight/languages/kotlin.dart';
import 'package:re_highlight/languages/makefile.dart';
import 'package:re_highlight/languages/markdown.dart';
import 'package:re_highlight/languages/python.dart';
import 'package:re_highlight/languages/rust.dart';
import 'package:re_highlight/languages/sql.dart';
import 'package:re_highlight/languages/swift.dart';
import 'package:re_highlight/languages/typescript.dart';
import 'package:re_highlight/languages/xml.dart';
import 'package:re_highlight/languages/yaml.dart';
import 'package:re_highlight/re_highlight.dart' show Mode;

import '../kit/kit.dart';

(String, Mode)? _language(String path) {
  final name = path.substring(path.lastIndexOf('/') + 1).toLowerCase();
  if (name == 'makefile') return ('makefile', langMakefile);
  return switch (name.substring(name.lastIndexOf('.') + 1)) {
    'ts' || 'tsx' || 'mts' => ('typescript', langTypescript),
    'js' || 'jsx' || 'mjs' || 'cjs' => ('javascript', langJavascript),
    'json' => ('json', langJson),
    'md' || 'markdown' || 'mdx' => ('markdown', langMarkdown),
    'yaml' || 'yml' => ('yaml', langYaml),
    'html' || 'htm' || 'xml' || 'svg' => ('xml', langXml),
    'css' => ('css', langCss),
    'go' => ('go', langGo),
    'dart' => ('dart', langDart),
    'py' => ('python', langPython),
    'rs' => ('rust', langRust),
    'swift' => ('swift', langSwift),
    'kt' => ('kotlin', langKotlin),
    'java' => ('java', langJava),
    'sql' => ('sql', langSql),
    'sh' || 'zsh' || 'bash' => ('bash', langBash),
    'toml' || 'ini' || 'env' || 'example' => ('ini', langIni),
    _ => null,
  };
}

/// Longer files stay without colours: a run through more would take a second
/// and tens of MB.
const _coloured = 1024 * 1024;

/// Null: plain text.
CodeHighlightTheme? codeTheme(String path) {
  final l = _language(path);
  return l == null
      ? null
      : CodeHighlightTheme(
          languages: {l.$1: CodeHighlightThemeMode(mode: l.$2, maxSize: _coloured)},
          theme: _styles(),
        );
}

Map<String, TextStyle> _styles() {
  // Plain colours: the painted lines are kept by their style, and a themed
  // colour would look the same to it in every theme.
  TextStyle c(Color color) => TextStyle(color: Color(color.toARGB32()));
  final key = c(PdColors.codeKeyword), text = c(PdColors.codeString), name = c(PdColors.codeFunction);
  final value = c(Ink.codeNumber), plain = c(PdColors.text), quiet = c(PdColors.codeComment);
  return {
    for (final s in ['keyword', 'meta keyword', 'selector-tag', 'section', 'bullet', 'doctag']) s: key,
    for (final s in ['string', 'regexp', 'link', 'char.escape', 'meta string']) s: text,
    for (final s in ['title', 'title.function', 'title.function_', 'function', 'title.class', 'title.class_', 'name'])
      s: name,
    for (final s in ['number', 'literal', 'built_in', 'type', 'attr', 'attribute', 'variable', 'symbol', 'code', 'tag'])
      s: value,
    for (final s in ['params', 'subst', 'property', 'punctuation', 'operator', 'variable.language']) s: plain,
    for (final s in ['comment', 'quote', 'meta']) s: quiet,
  };
}
