// Fictional people, computers and work, the same as in the design
// (design/canvas-b/tools/proto/data.js).

import '../models.dart';

const thisNode = 'mac';

/// The sample without the other computers, while there are no groups.
List<T> sampleOf<T>(List<T> all, String Function(T x) node, {required bool group}) => [
  for (final x in all)
    if (group || node(x) == thisNode) x,
];

const webApp = Place('mac', '~/code/web-app');
const apiMac = Place('mac', '~/code/api');
const docsSite = Place('mac', '~/code/docs-site');
const notesMac = Place('mac', '~/notes');
const apiMini = Place('mini', '~/code/api');
const infraMini = Place('mini', '~/code/infra');

/// The folders opened before, the newest first.
const samplePlaces = [webApp, apiMac, docsSite, notesMac, apiMini, infraMini];

const wave = SessionRef('mac', 'wave');
const intro = SessionRef('mac', 'intro');
const fixPaging = SessionRef('mac', 'fix');
const pnpmDev = SessionRef('mac', 'dev');
const rateTests = SessionRef('mac', 'rate');
const migrate = SessionRef('mini', 'mig');
const seed = SessionRef('mac', 'seed');
const evals = SessionRef('mini', 'evals');

const sampleSessions = [
  Session(
    ref: wave,
    name: 'Wave 2 build',
    place: webApp,
    state: SessionState.ask,
    age: '2 m',
    ask: Ask(req: 'wave-1', what: 'Run', detail: 'pnpm test --filter paging'),
    contextLeft: 39,
    tokens: 122000,
    cost: 1.84,
  ),
  Session(
    ref: intro,
    name: 'Rewrite intro',
    place: docsSite,
    state: SessionState.ask,
    age: '6 m',
    ask: Ask(req: 'intro-1', what: 'Edit', detail: 'docs/intro.md', trail: '+12 −3'),
    tokens: 18000,
    cost: .21,
  ),
  Session(
    ref: fixPaging,
    name: 'Fix paging',
    place: webApp,
    state: SessionState.work,
    age: '8 m',
    now: 'Editing orders.tsx',
    model: 'Sonnet 5.5',
    contextLeft: 71,
    tokens: 58000,
    cost: .47,
  ),
  Session(
    ref: pnpmDev,
    name: 'pnpm dev',
    place: webApp,
    state: SessionState.work,
    age: '2 h',
    now: 'Terminal, port 5173',
    kind: SessionKind.terminal,
    terminal: 'dev',
  ),
  Session(
    ref: rateTests,
    name: 'Rate-limit tests',
    place: apiMac,
    state: SessionState.work,
    age: '12 m',
    now: 'Writing the burst case',
    tokens: 41000,
    cost: .52,
  ),
  Session(
    ref: migrate,
    name: 'Migrate users',
    place: apiMini,
    state: SessionState.work,
    age: '31 m',
    now: 'Migration step 3 of 7',
    tokens: 90000,
    cost: 1.1,
  ),
  Session(
    ref: seed,
    name: 'Seed data',
    place: apiMac,
    state: SessionState.done,
    age: '4 m',
    now: '240 orders seeded',
    tokens: 9000,
    cost: .08,
  ),
  Session(
    ref: evals,
    name: 'Nightly evals',
    place: apiMini,
    state: SessionState.done,
    age: '1 h',
    now: '212 of 214 passed',
    tokens: 77000,
    cost: .93,
  ),
];

const sampleHistory = [
  HistoryEntry('h1', 'Add CSV export to orders', 'Yesterday', webApp, 46),
  HistoryEntry('h2', 'Fix flaky paging test', 'Yesterday', webApp, 18),
  HistoryEntry('h3', 'Rate limiter: token bucket', 'Mon', apiMac, 72),
  HistoryEntry('h4', 'Rewrite the install guide', 'Mon', docsSite, 31),
  HistoryEntry('h5', 'Upgrade to pnpm 9', 'Sun', webApp, 12),
  HistoryEntry('h6', 'Migrate users table, dry run', 'Sat', apiMini, 55),
  HistoryEntry('h7', 'Orders table skeleton', '26 Dec', webApp, 64),
  HistoryEntry('h8', 'Auth middleware review', '24 Dec', apiMac, 23),
  HistoryEntry('h9', 'Docs search index', '23 Dec', docsSite, 40),
  HistoryEntry('h10', 'Seed script for staging', '22 Dec', apiMini, 15),
  HistoryEntry('h11', 'Wave 1: orders list', '20 Dec', webApp, 118),
  HistoryEntry('h12', 'Set up CI for docs', '19 Dec', docsSite, 27),
];

const sampleDevices = [
  Device(id: 'mac', name: 'MacBook', kind: DeviceKind.laptop, state: DeviceState.on, status: 'On', isThis: true),
  Device(
    id: 'mini',
    name: 'Mac mini',
    kind: DeviceKind.desktop,
    state: DeviceState.connected,
    status: 'Connected',
    paired: '12 Nov',
  ),
  Device(
    id: 'studio',
    name: 'Studio',
    kind: DeviceKind.desktop,
    state: DeviceState.unreachable,
    status: 'Not reachable',
    paired: '12 Nov',
    seen: '3 h ago',
  ),
  Device(
    id: 'iphone',
    name: 'Dina’s iPhone',
    kind: DeviceKind.phone,
    state: DeviceState.connected,
    status: 'Connected',
    about: 'iPhone · Playdown app',
    via: 'iOS app',
    paired: '12 Nov 2026',
    seen: 'Now',
  ),
  Device(
    id: 'tablet',
    name: 'Work tablet',
    kind: DeviceKind.tablet,
    state: DeviceState.away,
    status: '2 h ago',
    about: 'iPad · Browser',
    via: 'iPad, in a browser',
    viewOnly: true,
    paired: '20 Nov 2026',
    seen: '2 hours ago',
  ),
  Device(
    id: 'office',
    name: 'Office PC',
    kind: DeviceKind.browser,
    state: DeviceState.away,
    status: 'Yesterday',
    about: 'Windows · Chrome',
    via: 'Chrome on Windows',
    viewOnly: true,
    paired: '2 Dec 2026',
    seen: 'Yesterday',
  ),
];

/// What pairing adds in this round.
const sampleNewDevice = Device(
  id: 'galaxy',
  name: 'Galaxy Tab',
  kind: DeviceKind.tablet,
  state: DeviceState.connected,
  status: 'Connected',
  about: 'Tablet · Playdown app',
  via: 'Android app',
  paired: '30 Dec 2026',
  seen: 'Now',
);

/// Eight letters and digits without 0 O 1 I, as the phone app takes it.
const samplePairCode = 'K7Q2-9XMF';
const samplePairAddress = 'mac.tail1234.ts.net';

/// What a browser asks for instead: six digits, only while HTTPS is on.
const sampleBrowserCode = '481 207';

/// A browser with the right code is in at once; nobody is asked.
const sampleNewBrowser = Device(
  id: 'safari',
  name: 'Safari on iPad',
  kind: DeviceKind.browser,
  state: DeviceState.connected,
  status: 'Connected',
  about: 'iPad · Safari',
  via: 'Safari on iPad',
  paired: '30 Dec 2026',
  seen: 'Now',
);

// Heights of the design's lines, 0 to 38 downwards.
double _up(num y) => 1 - y / 38;

final Map<String, ComputerLoad> sampleLoads = {
  'mac': ComputerLoad(
    cpu: 34,
    memUsed: 11.2,
    memTotal: 16,
    cores: 8,
    swap: 1.2,
    cpuTrend: [
      for (final y in const [26, 24, 27, 22, 25, 18, 21, 14, 19, 23, 12, 16, 9, 15, 20, 13, 17, 22, 19, 25]) _up(y),
    ],
    memTrend: [
      for (final y in const [15, 15, 14, 14, 13, 13, 12, 12, 11]) _up(y),
    ],
    processes: const [
      Process('node, pnpm dev', 41, '1.2 GB'),
      Process('claude', 9, '640 MB'),
      Process('Playdown', 4, '310 MB'),
      Process('zsh', 1, '12 MB'),
    ],
  ),
  'mini': ComputerLoad(
    cpu: 62,
    memUsed: 7.7,
    memTotal: 16,
    cores: 8,
    cpuTrend: [
      for (final y in const [20, 18, 22, 15, 17, 12, 14, 10, 13, 16, 9, 12, 11, 15]) _up(y),
    ],
    memTrend: [
      for (final y in const [20, 20, 19, 19, 20, 20, 19, 20]) _up(y),
    ],
    processes: const [
      Process('postgres', 38, '2.1 GB'),
      Process('go, migrate', 17, '420 MB'),
      Process('claude', 6, '590 MB'),
    ],
  ),
};

const samplePlan = 'Max plan';
const sampleLimits = [Limit('5H', '5-hour', 'resets in 1 h 40 m', 38), Limit('W', 'Weekly', 'resets Mon 09:00', 19)];

/// Folders that were never opened, on each computer.
const sampleFolders = {
  'mac': ['~/code/design-kit', '~/code/scripts', '~/Documents/letters'],
  'mini': ['~/code/billing', '~/backups'],
};
