// File type and folder icons, 16 pixels, by the full name of the file.

import 'package:flutter/widgets.dart';

import 'file_icon_shapes.dart';
import 'icon.dart';

/// The icon of a file: `FileIcon('paging.ts')`. A path works too.
class FileIcon extends StatelessWidget {
  const FileIcon(this.name, {super.key, this.size = 16});

  final String name;
  final double size;

  @override
  Widget build(BuildContext context) => ExcludeSemantics(
    child: CustomPaint(size: Size.square(size), painter: FileIconPainter(fileIcon(name))),
  );
}

/// What the app can do with a file; its icon is [fileIcon].
enum FileType { ts, md, json, yaml, html, git, image, svg, sheet, shell, page }

FileType fileType(String path) {
  final name = path.substring(path.lastIndexOf('/') + 1).toLowerCase();
  if (name.startsWith('.git')) return FileType.git;
  if (name.startsWith('.env')) return FileType.page;
  return switch (name.substring(name.lastIndexOf('.') + 1)) {
    'ts' || 'tsx' => FileType.ts,
    'md' || 'markdown' || 'mdx' => FileType.md,
    'json' => FileType.json,
    'yaml' || 'yml' => FileType.yaml,
    'html' || 'htm' => FileType.html,
    'png' || 'jpg' || 'jpeg' || 'gif' || 'webp' || 'avif' || 'ico' => FileType.image,
    'svg' => FileType.svg,
    'csv' || 'xls' || 'xlsx' || 'tsv' => FileType.sheet,
    'sh' || 'zsh' || 'bash' => FileType.shell,
    _ => FileType.page,
  };
}

/// The name of its shape in [fileIconShapes].
String fileIcon(String path) {
  final name = path.substring(path.lastIndexOf('/') + 1).toLowerCase();
  final whole = _names[name];
  if (whole != null) return whole;
  if (name.startsWith('.git')) return 'git';
  if (name.startsWith('.env')) return 'settings';
  if (name.startsWith('dockerfile') || name.startsWith('docker-compose') || name.startsWith('compose.y')) {
    return 'docker';
  }
  if (path.contains('.github/workflows/')) return 'github-actions-workflow';
  if (RegExp(r'^(readme|license|licence)\b').firstMatch(name)?[1] case final start?) {
    return start == 'readme' ? 'readme' : 'license';
  }
  final parts = name.split('.');
  if (parts.length > 2) {
    final kind = parts[parts.length - 2], end = parts.last;
    if (kind == 'config' || kind == 'workspace') {
      final tool = _tools[parts.first];
      if (tool != null) return tool;
    }
    if (kind == 'd' && end == 'ts') return 'typescript-def';
    if (kind == 'test' || kind == 'spec') {
      if (end.startsWith('ts') || end == 'mts') return 'test-ts';
      if (end.startsWith('js') || end == 'mjs') return 'test-js';
    }
  }
  if (name.startsWith('tsconfig') && parts.last == 'json') return 'tsconfig';
  return _ends[parts.last] ?? 'file';
}

const _names = {
  'package.json': 'nodejs',
  '.nvmrc': 'nodejs',
  '.node-version': 'nodejs',
  'package-lock.json': 'npm',
  '.npmrc': 'npm',
  'pnpm-lock.yaml': 'pnpm',
  'pnpm-workspace.yaml': 'pnpm',
  'yarn.lock': 'yarn',
  '.yarnrc.yml': 'yarn',
  'bun.lock': 'bun',
  'bun.lockb': 'bun',
  'bunfig.toml': 'bun',
  'claude.md': 'claude',
  'claude.local.md': 'claude',
  'makefile': 'makefile',
  'cmakelists.txt': 'cmake',
  'go.mod': 'go',
  'go.sum': 'go',
  'go.work': 'go',
  '.dockerignore': 'docker',
  '.gitlab-ci.yml': 'gitlab',
  '.prettierrc': 'prettier',
  '.prettierignore': 'prettier',
  '.eslintrc': 'eslint',
  '.eslintrc.json': 'eslint',
  '.eslintignore': 'eslint',
  '.editorconfig': 'settings',
  'nginx.conf': 'nginx',
  'gemfile': 'ruby',
  'rakefile': 'ruby',
  'podfile': 'ruby',
  'copying': 'license',
  'androidmanifest.xml': 'android',
};

/// 'vite.config.ts'
const _tools = {
  'vite': 'vite',
  'vitest': 'vitest',
  'webpack': 'webpack',
  'tailwind': 'tailwindcss',
  'eslint': 'eslint',
  'prettier': 'prettier',
  'next': 'next',
  'svelte': 'svelte',
  'astro': 'astro',
  'jest': 'jest',
  'playwright': 'playwright',
};

const _ends = {
  'ts': 'typescript',
  'mts': 'typescript',
  'cts': 'typescript',
  'tsx': 'react_ts',
  'jsx': 'react',
  'js': 'javascript',
  'mjs': 'javascript',
  'cjs': 'javascript',
  'json': 'json',
  'jsonc': 'json',
  'jsonl': 'json',
  'md': 'markdown',
  'markdown': 'markdown',
  'mdx': 'markdown',
  'yaml': 'yaml',
  'yml': 'yaml',
  'toml': 'toml',
  'xml': 'xml',
  'plist': 'xml',
  'html': 'html',
  'htm': 'html',
  'css': 'css',
  'scss': 'sass',
  'sass': 'sass',
  'less': 'less',
  'vue': 'vue',
  'svelte': 'svelte',
  'astro': 'astro',
  'go': 'go',
  'dart': 'dart',
  'py': 'python',
  'pyi': 'python',
  'ipynb': 'jupyter',
  'rs': 'rust',
  'swift': 'swift',
  'kt': 'kotlin',
  'kts': 'kotlin',
  'java': 'java',
  'class': 'java',
  'jar': 'java',
  'gradle': 'gradle',
  'c': 'c',
  'h': 'h',
  'cc': 'cpp',
  'cpp': 'cpp',
  'cxx': 'cpp',
  'hpp': 'hpp',
  'hh': 'hpp',
  'm': 'objective-c',
  'mm': 'objective-c',
  'cs': 'csharp',
  'php': 'php',
  'rb': 'ruby',
  'lua': 'lua',
  'pl': 'perl',
  'r': 'r',
  'scala': 'scala',
  'ex': 'elixir',
  'exs': 'elixir',
  'zig': 'zig',
  'sol': 'solidity',
  'cmake': 'cmake',
  'mk': 'makefile',
  'tf': 'terraform',
  'tfvars': 'terraform',
  'proto': 'proto',
  'graphql': 'graphql',
  'gql': 'graphql',
  'prisma': 'prisma',
  'http': 'http',
  'sh': 'console',
  'zsh': 'console',
  'bash': 'console',
  'fish': 'console',
  'bat': 'console',
  'cmd': 'console',
  'ps1': 'powershell',
  'sql': 'database',
  'db': 'database',
  'sqlite': 'database',
  'sqlite3': 'database',
  'png': 'image',
  'jpg': 'image',
  'jpeg': 'image',
  'gif': 'image',
  'webp': 'image',
  'avif': 'image',
  'heic': 'image',
  'ico': 'image',
  'icns': 'image',
  'svg': 'svg',
  'mp3': 'audio',
  'wav': 'audio',
  'm4a': 'audio',
  'flac': 'audio',
  'ogg': 'audio',
  'mp4': 'video',
  'mov': 'video',
  'mkv': 'video',
  'webm': 'video',
  'ttf': 'font',
  'otf': 'font',
  'woff': 'font',
  'woff2': 'font',
  'pdf': 'pdf',
  'doc': 'word',
  'docx': 'word',
  'ppt': 'powerpoint',
  'pptx': 'powerpoint',
  'csv': 'table',
  'tsv': 'table',
  'xls': 'table',
  'xlsx': 'table',
  'txt': 'document',
  'rtf': 'document',
  'log': 'log',
  'diff': 'diff',
  'patch': 'diff',
  'zip': 'zip',
  'gz': 'zip',
  'tgz': 'zip',
  'tar': 'zip',
  '7z': 'zip',
  'rar': 'zip',
  'dmg': 'zip',
  'exe': 'exe',
  'bin': 'exe',
  'apk': 'android',
  'ini': 'settings',
  'conf': 'settings',
  'cfg': 'settings',
  'env': 'settings',
  'properties': 'settings',
  'lock': 'lock',
  'key': 'key',
  'pem': 'certificate',
  'crt': 'certificate',
  'cer': 'certificate',
  'p12': 'certificate',
};

/// All that [fileIcon] can answer, for the test.
Iterable<String> get fileIconNames => {..._names.values, ..._tools.values, ..._ends.values};

class FileIconPainter extends CustomPainter {
  const FileIconPainter(this.icon);

  final String icon;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.scale(size.width / 24);
    for (final (color, path) in fileIconShapes[icon]!) {
      canvas.drawPath(svgPath(path), Paint()..color = Color(color));
    }
  }

  @override
  bool shouldRepaint(FileIconPainter old) => old.icon != icon;
}

/// A folder in the tree, coloured by its name as in the design.
class FolderIcon extends StatelessWidget {
  const FolderIcon(this.name, {super.key, this.size = 16});

  final String name;
  final double size;

  static const _shape =
      'M3 6.5a2 2 0 0 1 2-2h3.6a2 2 0 0 1 1.6.8l.9 1.2H19a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-10z';

  @override
  Widget build(BuildContext context) => PdIcon(
    _shape,
    size: size,
    color: switch (name.substring(name.lastIndexOf('/') + 1)) {
      'docs' => const Color(0xFF42A5F5),
      'public' || 'assets' => const Color(0xFFFFCA28),
      'src' || 'lib' => const Color(0xFF4CAF50),
      'components' => const Color(0xFF7E57C2),
      'tests' || 'test' => const Color(0xFFE57373),
      _ => const Color(0xFF90A4AE),
    },
  );
}
