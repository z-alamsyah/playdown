// The fictional chats, in the wire format of the phone app (data/sync): a list
// of turns per session, and what waits for an answer.

import '../models.dart';
import 'data.dart';

typedef Json = Map<String, dynamic>;

Json user(String text) => {'d': true, 'u': text, 'rows': <Json>[]};
Json reply(List<Json> rows, {bool done = true}) => {'d': done, 'rows': rows};
Json text(String x) => {'t': 'text', 'x': x};

/// [trail]: '+38 −12' or '6.1s'. [state]: '', 'run' or 'err'.
Json tool(
  String name,
  String detail, {
  String trail = '',
  String state = 'ok',
  String? cmd,
  String? out,
  List<List<String>>? diff,
}) => {
  't': 'tool',
  'n': name,
  'v': name,
  'd': detail,
  'bg': trail,
  's': state,
  'cmd': ?cmd,
  'out': ?out,
  'diff': ?diff,
};

Json todos(List<(String, String)> items) => {
  't': 'tool',
  'n': 'TodoWrite',
  'v': 'Todo',
  'd': '${items.where((i) => i.$1 == 'completed').length} of ${items.length} done',
  's': 'ok',
  'todos': [
    for (final (state, what) in items) [state, what],
  ],
};

const _tableDiff = [
  ['-', '      {orders.map((o) => <Row key={o.id} order={o} />)}'],
  ['+', '      {orders.map((o) => <Row key={o.id} order={o} />)}'],
  ['+', '      <tr ref={lastRow} />'],
];

final Map<SessionRef, List<Json>> sampleTurns = {
  wave: [
    user('Read docs/plan.md and tell me what wave 2 needs.'),
    reply([
      tool('Read', 'docs/plan.md', trail: '15 lines'),
      text(
        'Wave 2 has three parts: cursor paging, table states and checks. I would start with paging, the rest builds on it.',
      ),
    ]),
    user('Build wave 2 from docs/plan.md. Start with cursor paging on the orders list.'),
    reply([
      text('Cursor paging is in for `listOrders`. The table asks for the next page when you scroll to the end.'),
      tool(
        'Edit',
        'src/api/paging.ts',
        trail: '+38 −12',
        diff: const [
          ['-', 'export async function listOrders(page = 1) {'],
          ['+', 'export async function listOrders('],
          ['+', '  cursor: Cursor = null,'],
          ['+', '  limit = PAGE_SIZE,'],
          ['+', '): Promise<Page<Order>> {'],
        ],
      ),
      tool('Edit', 'src/routes/orders.tsx', trail: '+21 −9', diff: _tableDiff),
    ], done: false),
  ],
  fixPaging: [
    user('The paging tests fail on the last page. Fix them.'),
    reply([
      tool(
        'Bash',
        'pnpm test --filter paging',
        trail: '6.1s',
        cmd: 'pnpm test --filter paging',
        out: ' ✓ src/api/paging.test.ts (14)\n\n Tests  14 passed (14)',
      ),
      text('All 14 paging tests pass.'),
    ]),
    user('Tests pass. Now the table: load the next page when the last row is visible.'),
    reply([
      text('I’ll add a sentinel row to `OrderTable` and fetch when it enters the viewport.'),
      tool('Edit', 'src/routes/orders.tsx', trail: '+9 −3', diff: _tableDiff),
      tool('Bash', 'pnpm typecheck', trail: '3.2s', cmd: 'pnpm typecheck', out: 'No errors.'),
      todos(const [
        ('completed', 'Cursor paging in the API client'),
        ('completed', 'Paging tests'),
        ('in_progress', 'Sentinel row in the orders table'),
        ('pending', 'Loading and error rows'),
      ]),
    ], done: false),
  ],
  intro: [
    user('Rewrite the intro of the docs site. Keep it short.'),
    reply([
      tool('Read', 'docs/intro.md', trail: '3 lines'),
      text('I have a shorter intro ready and want to write it to the file.'),
    ], done: false),
  ],
  rateTests: [
    user('Add tests for the rate limiter.'),
    reply([
      tool('Read', 'internal/limit/bucket.go', trail: '84 lines'),
      text('Writing the burst and refill cases.'),
    ], done: false),
  ],
  migrate: [
    user('Run the users migration, one step at a time.'),
    reply([
      tool('Bash', 'make migrate-step', trail: '2 m 10 s', cmd: 'make migrate-step', out: 'step 2 of 7 done'),
      text('Step 3 of 7 is running.'),
    ], done: false),
  ],
  seed: [
    user('Seed 240 orders for the paging demo.'),
    reply([
      tool('Bash', 'go run ./cmd/seed -n 240', trail: '3.8s', cmd: 'go run ./cmd/seed -n 240', out: '240 orders added'),
      text('240 orders are in the database.'),
    ]),
  ],
  evals: [
    user('Run the nightly evals.'),
    reply([text('212 of 214 passed. Two cases time out.')]),
  ],
};

/// What the agent waits for, as the phone's pending card reads it.
final Map<SessionRef, Json> samplePending = {
  wave: {
    'r': 'wave-1',
    'n': 'Bash',
    'v': 'Bash',
    'd': 'pnpm test --filter paging',
    'cmd': 'pnpm test --filter paging',
    'always': "and don't ask again for Bash(pnpm test:*)",
  },
  intro: {
    'r': 'intro-1',
    'n': 'Edit',
    'v': 'Edit',
    'd': 'docs/intro.md',
    'diff': [
      ['-', 'This site explains how the orders app works, how to install it, and how to change it.'],
      ['+', 'Install the orders app and run your first export in five minutes.'],
    ],
    'always': 'allow all edits during this session',
  },
};

Json sampleQuestion(String req) => {
  'r': req,
  'n': 'AskUserQuestion',
  'q': [
    {
      'q': 'How should the table load more rows?',
      'h': 'Paging',
      'm': false,
      'o': [
        {'l': 'On scroll', 'd': 'The next page comes by itself'},
        {'l': 'With a button', 'd': 'The user asks for it'},
      ],
    },
  ],
};

Json samplePlanCard(String req) => {
  'r': req,
  'n': 'ExitPlanMode',
  'plan':
      '## Loading and error rows\n\n'
      '1. Add `StateRow` with three looks: loading, empty, error.\n'
      '2. Use it in `src/components/OrderTable.tsx`.\n'
      '3. Reset the cursor when the sort changes.\n\n'
      'Then I run `pnpm test`.',
};

Json samplePermission(String req) => {
  'r': req,
  'n': 'Bash',
  'v': 'Bash',
  'd': 'pnpm build',
  'cmd': 'pnpm build',
  'always': "and don't ask again for Bash(pnpm build:*)",
};

/// Agents that work one after the other, still running.
final sampleWorkflow = <Json>[
  text('I split it up: some look, others check.'),
  {
    't': 'tool',
    'id': 'wf1',
    'n': 'Workflow',
    'v': 'Workflow',
    'd': 'review-orders',
    's': 'run',
    'wf': {
      'nm': 'review-orders',
      'st': 'running',
      'el': 74000,
      'tk': 48200,
      'cur': 1,
      'nx': 'Report',
      'ph': [
        ['Look', 'done'],
        ['Check', 'now'],
        ['Report', ''],
      ],
      'ag': [
        {'l': 'paging', 's': 'ok', 'tc': 9, 'tk': 14100, 'ms': 38000, 'ln': 'No page comes twice.'},
        {
          'l': 'table states',
          's': 'run',
          'tc': 5,
          'tk': 11800,
          'el': 31000,
          'st': ['Read src/components/OrderTable.tsx'],
        },
        {
          'l': 'export',
          's': 'run',
          'tc': 3,
          'tk': 7200,
          'el': 22000,
          'st': ['Search allOrders in src'],
        },
      ],
    },
  },
];

const sampleRunningWorkflow = {
  'id': 'wf1',
  'nm': 'review-orders',
  'ag': [
    ['table states', 'Read src/components/OrderTable.tsx'],
    ['export', 'Search allOrders in src'],
  ],
};

/// Two agents in the background, and a command.
final sampleAgents = <Json>[
  text('Two agents look at it in the background. You can keep writing.'),
  {...tool('Agent', 'Explore · Find every place a cursor is kept', state: 'run', trail: 'running'), 'id': 'ag1'},
  {...tool('Agent', 'Explore · List tests without an empty page', state: 'run', trail: 'running'), 'id': 'ag2'},
];

const sampleBackground = [
  {
    'id': 'ag1',
    'k': 'agent',
    'nm': 'Find every place a cursor is kept',
    'ty': 'Explore',
    'ln': 'Read paging.ts',
    'el': 21000,
  },
  {
    'id': 'ag2',
    'k': 'agent',
    'nm': 'List tests without an empty page',
    'ty': 'Explore',
    'ln': 'Search tests',
    'el': 20000,
  },
  {'id': 'sh1', 'k': 'cmd', 'nm': 'pnpm dev', 'el': 312000},
];

/// The rows and the line under the name after "yes" to a sample permission.
({Json row, String text, String now}) sampleAllowed(SessionRef ref, String cmd) => switch (ref) {
  wave => (
    row: tool(
      'Bash',
      'pnpm test --filter paging',
      trail: '6.1s',
      cmd: 'pnpm test --filter paging',
      out: ' Tests  14 passed (14)',
    ),
    text: 'All 14 paging tests pass. Wave 2 is ready to look at.',
    now: 'All 14 paging tests pass',
  ),
  intro => (
    row: tool('Edit', 'docs/intro.md', trail: '+12 −3'),
    text: 'The intro is rewritten.',
    now: 'The intro is rewritten',
  ),
  _ => (row: tool('Bash', cmd, trail: '4.2s', cmd: cmd), text: 'Done.', now: 'Finished'),
};

/// The last: an earlier version.
const sampleModels = [
  ('opus', 'Opus 5.5', false),
  ('sonnet', 'Sonnet 5.5', false),
  ('haiku', 'Haiku 5.5', false),
  ('claude-opus-4-6', 'Opus 4.6', true),
];
const sampleEfforts = [('low', 'Low'), ('medium', 'Medium'), ('high', 'High'), ('max', 'Max')];
const sampleModes = [
  ('default', 'Ask first', 'Asks before it edits or runs'),
  ('acceptEdits', 'Accept edits', 'Edits files without asking'),
  ('plan', 'Plan', 'Reads only, then shows a plan'),
  ('bypassPermissions', 'Bypass permissions', 'Never asks'),
];

/// What "/" offers in the message field.
const sampleSlashCommands = [
  ['compact', 'Make room in the context'],
  ['clear', 'Start over'],
  ['review', 'Look at the changes'],
];
