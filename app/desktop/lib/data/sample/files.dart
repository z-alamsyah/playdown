// The fictional files of web-app (design/canvas-b/tools/proto/files.py) and a
// few of the other folders. Paths are relative to the folder.

import '../../state/files.dart' show FileFact;
import '../models.dart';

final Map<Place, Map<String, String>> sampleFiles = {
  const Place('mac', '~/code/web-app'): _webApp,
  const Place('mac', '~/code/api'): _api,
  const Place('mini', '~/code/api'): _api,
  const Place('mac', '~/code/docs-site'): _docsSite,
  const Place('mac', '~/notes'): _notes,
  const Place('mini', '~/code/infra'): _infra,
};

const _webApp = {
  '.claude/settings.json': r'''
{
  "permissions": {
    "allow": ["Bash(pnpm typecheck)"]
  }
}''',
  'docs/plan.md': r'''
# Wave 2 plan

## 1. Cursor paging
Orders load 50 at a time. The table asks for the next page when the last row scrolls into view.
- The API returns `next_cursor` with every page.
- Keep the old `?page=` parameter for one release.
- CSV export walks every page on the server.

## 2. Table states
- Loading, empty and error rows share one component.
- Sorting resets the cursor.

## 3. Checks
- Paging tests cover the last page and an empty list.''',
  'docs/wave-1.md': r'''
# Wave 1

- Orders list with 50 rows.
- CSV export, first version.''',
  'docs/wave-2.md': r'''
# Wave 2

See plan.md for the steps.
- Cursor paging
- Table states''',
  'public/404.html': r'''
<!doctype html>
<title>Not found</title>
<p>This page does not exist.</p>''',
  'src/api/client.ts': r'''
export const api = {
  async get(path: string, opts = {}) {
    const res = await fetch(url(path, opts));
    if (!res.ok) throw new Error(res.statusText);
    return { data: await res.json() };
  },
};''',
  'src/api/paging.test.ts': r'''
import { listOrders } from "./paging";

test("last page has no cursor", async () => {
  const page = await listOrders("end");
  expect(page.next).toBe(null);
});''',
  'src/api/types.ts': r'''
export type Order = { id: string; total: number };

export type Page<T> = { items: T[]; next: string | null };''',
  'src/components/OrderTable.tsx': r'''
export function OrderTable({ rows, children }) {
  return (
    <table>
      {rows.map((o) => <Row key={o.id} order={o} />)}
      {children}
    </table>
  );
}''',
  'src/hooks/useCursor.ts': r'''
export function useCursor() {
  const [cursor, setCursor] = useState<Cursor>(null);
  return { cursor, setCursor };
}''',
  'src/routes/index.tsx': r'''
export function Home() {
  return <Link to="/orders">Orders</Link>;
}''',
  'src/routes/order.tsx': r'''
export function OrderPage({ id }) {
  const order = useOrder(id);
  return <OrderDetail order={order} />;
}''',
  'src/routes/orders.tsx': r'''
import { listOrders } from "../api/paging";

export function Orders() {
  const [pages, setPages] = useState([first]);
  const next = pages.at(-1)?.next ?? null;
  const more = () => next && load(next);
  return (
    <OrderTable rows={rows}>
      <Sentinel onSeen={more} />
    </OrderTable>
  );
}''',
  'src/styles/theme.ts': r'''
export const theme = {
  row: 36,
  gap: 8,
};''',
  'src/main.tsx': r'''
import { Orders } from "./routes/orders";

createRoot(root).render(<Orders />);''',
  'tests/orders.test.ts': r'''
test("orders load the next page", async () => {
  const page = await open("/orders");
  await page.scrollToEnd();
  expect(page.rows()).toBe(100);
});''',
  '.env.example': r'''
API_URL=http://localhost:8080
PAGE_SIZE=50''',
  '.gitignore': r'''
node_modules
dist
.env''',
  'index.html': r'''
<!doctype html>
<div id="root"></div>
<script type="module" src="/src/main.tsx"></script>''',
  'package.json': r'''
{
  "name": "web-app",
  "scripts": {
    "dev": "vite",
    "test": "vitest"
  }
}''',
  'pnpm-lock.yaml': r'''
lockfileVersion: '9.0'

settings:
  autoInstallPeers: true''',
  'README.md': r'''
# web-app

The orders screen.
- Run `pnpm dev` to start.
- Run `pnpm test` to test.''',
  'tsconfig.json': r'''
{
  "compilerOptions": {
    "strict": true,
    "jsx": "react-jsx"
  }
}''',
  'src/api/paging.ts': r'''
import { api } from "./client";
import type { Order, Page } from "./types";

const PAGE_SIZE = 50;

export type Cursor = string | null;

export async function listOrders(
  cursor: Cursor = null,
  limit = PAGE_SIZE,
): Promise<Page<Order>> {
  const res = await api.get("/orders", {
    params: { cursor, limit },
  });
  return {
    items: res.data.items,
    next: res.data.next_cursor,
  };
}

// Walk every page. Used by the CSV export.
export async function* allOrders() {
  let cursor: Cursor = null;
  do {
    const page = await listOrders(cursor);
    yield* page.items;
    cursor = page.next;
  } while (cursor);
}''',
};

/// Files of api that cannot be opened, shown or saved like the others.
const sampleFacts = {
  'db/dump.sql': FileFact.tooLarge,
  'bin/api.bin': FileFact.notText,
  'reports/load.html': FileFact.noPreview,
  'LICENSE': FileFact.readOnly,
  'deploy/prod.env.example': FileFact.locked,
};

const _api = {
  'db/dump.sql': '',
  'bin/api.bin': '',
  'reports/load.html': '<h1>Load test</h1>\n<p>Every request, one row each.</p>',
  'LICENSE': 'All rights reserved.\n\nThis is a sample.',
  'deploy/prod.env.example': 'PORT=8080\nLOG_LEVEL=info',
  'cmd/seed/main.go': r'''
package main

import "flag"

func main() {
	n := flag.Int("n", 100, "orders to add")
	flag.Parse()
	seed(*n)
}''',
  'internal/limit/bucket.go': r'''
package limit

// Bucket lets n calls through at once, then rate calls a second.
type Bucket struct {
	n    int
	rate float64
	left float64
}

func (b *Bucket) Allow() bool {
	if b.left < 1 {
		return false
	}
	b.left--
	return true
}''',
  'internal/limit/bucket_test.go': r'''
package limit

import "testing"

func TestBurst(t *testing.T) {
	b := &Bucket{n: 5, rate: 1, left: 5}
	for i := 0; i < 5; i++ {
		if !b.Allow() {
			t.Fatal("burst too small")
		}
	}
}''',
  'Makefile': r'''
migrate-step:
	go run ./cmd/migrate -steps 1''',
  'go.mod': r'''
module example.com/api

go 1.24''',
  'README.md': r'''
# api

The orders API.''',
};

const _docsSite = {
  'docs/intro.md': r'''
# Introduction

This site explains how the orders app works, how to install it, and how to change it.''',
  'docs/install.md': r'''
# Install

1. Install Node 22.
2. Run `pnpm install`.
3. Run `pnpm dev`.''',
  'package.json': r'''
{
  "name": "docs-site",
  "private": true
}''',
  'README.md': r'''
# docs-site

The documentation.''',
};

const _notes = {
  'ideas.md': r'''
# Ideas

- Export orders as a spreadsheet.
- Dark charts.''',
  'todo.md': r'''
# To do

- [ ] Look at the wave 2 build
- [x] Pair the tablet''',
};

const _infra = {
  'deploy.yaml': r'''
service: orders
replicas: 2''',
  'README.md': r'''
# infra

How the servers are set up.''',
};

/// Typed but not saved when the app opens: the dot on paging.ts.
final Map<Place, Map<String, String>> sampleDrafts = {
  const Place('mac', '~/code/web-app'): {
    'src/api/paging.ts': _webApp['src/api/paging.ts']!.replaceFirst('next_cursor,', 'next_cursor ?? null,'),
  },
};
