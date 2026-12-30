# sample files of the prototype
F={}
F[".claude/settings.json"]='{\n  "permissions": {\n    "allow": ["Bash(pnpm typecheck)"]\n  }\n}'
F["docs/plan.md"]='''# Wave 2 plan

## 1. Cursor paging
Orders load 50 at a time. The table asks for the next page when the last row scrolls into view.
- The API returns `next_cursor` with every page.
- Keep the old `?page=` parameter for one release.
- CSV export walks every page on the server.

## 2. Table states
- Loading, empty and error rows share one component.
- Sorting resets the cursor.

## 3. Checks
- Paging tests cover the last page and an empty list.'''
F["docs/wave-1.md"]='# Wave 1\n\n- Orders list with 50 rows.\n- CSV export, first version.'
F["docs/wave-2.md"]='# Wave 2\n\nSee plan.md for the steps.\n- Cursor paging\n- Table states'
F["public/404.html"]='<!doctype html>\n<title>Not found</title>\n<p>This page does not exist.</p>'
F["src/api/client.ts"]='export const api = {\n  async get(path: string, opts = {}) {\n    const res = await fetch(url(path, opts));\n    if (!res.ok) throw new Error(res.statusText);\n    return { data: await res.json() };\n  },\n};'
F["src/api/paging.test.ts"]='import { listOrders } from "./paging";\n\ntest("last page has no cursor", async () => {\n  const page = await listOrders("end");\n  expect(page.next).toBe(null);\n});'
F["src/api/types.ts"]='export type Order = { id: string; total: number };\n\nexport type Page<T> = { items: T[]; next: string | null };'
F["src/components/OrderTable.tsx"]='export function OrderTable({ rows, children }) {\n  return (\n    <table>\n      {rows.map((o) => <Row key={o.id} order={o} />)}\n      {children}\n    </table>\n  );\n}'
F["src/hooks/useCursor.ts"]='export function useCursor() {\n  const [cursor, setCursor] = useState<Cursor>(null);\n  return { cursor, setCursor };\n}'
F["src/routes/index.tsx"]='export function Home() {\n  return <Link to="/orders">Orders</Link>;\n}'
F["src/routes/order.tsx"]='export function OrderPage({ id }) {\n  const order = useOrder(id);\n  return <OrderDetail order={order} />;\n}'
F["src/routes/orders.tsx"]='import { listOrders } from "../api/paging";\n\nexport function Orders() {\n  const [pages, setPages] = useState([first]);\n  const next = pages.at(-1)?.next ?? null;\n  const more = () => next && load(next);\n  return (\n    <OrderTable rows={rows}>\n      <Sentinel onSeen={more} />\n    </OrderTable>\n  );\n}'
F["src/styles/theme.ts"]='export const theme = {\n  row: 36,\n  gap: 8,\n};'
F["src/main.tsx"]='import { Orders } from "./routes/orders";\n\ncreateRoot(root).render(<Orders />);'
F["tests/orders.test.ts"]='test("orders load the next page", async () => {\n  const page = await open("/orders");\n  await page.scrollToEnd();\n  expect(page.rows()).toBe(100);\n});'
F[".env.example"]='API_URL=http://localhost:8080\nPAGE_SIZE=50'
F[".gitignore"]='node_modules\ndist\n.env'
F["index.html"]='<!doctype html>\n<div id="root"></div>\n<script type="module" src="/src/main.tsx"></script>'
F["package.json"]='{\n  "name": "web-app",\n  "scripts": {\n    "dev": "vite",\n    "test": "vitest"\n  }\n}'
F["pnpm-lock.yaml"]="lockfileVersion: '9.0'\n\nsettings:\n  autoInstallPeers: true"
F["README.md"]='# web-app\n\nThe orders screen.\n- Run `pnpm dev` to start.\n- Run `pnpm test` to test.'
F["tsconfig.json"]='{\n  "compilerOptions": {\n    "strict": true,\n    "jsx": "react-jsx"\n  }\n}'
