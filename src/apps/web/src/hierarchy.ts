/** A row the list already returned. A parent that is not among these rows is a root. */

export type TreeRow = { id?: unknown; parent?: unknown };

export type TreeNode<T> = {
  row: T;
  id: string;
  children: TreeNode<T>[];
};

export type Placed<T> = {
  node: TreeNode<T>;
  depth: number;
};

function text(value: unknown): string {
  if (typeof value === "string") return value;
  if (typeof value === "number" && Number.isFinite(value)) return String(value);
  if (value !== null && typeof value === "object" && "id" in value) {
    const id = (value as { id: unknown }).id;
    if (typeof id === "string") return id;
  }
  return "";
}

/**
 * Nest the rows that are already on the page.
 *
 * A parent this page does not hold becomes a root, so the tree shows only
 * what the list's own permission already returned. A cycle is shown once.
 */
export function tree<T extends TreeRow>(rows: readonly T[]): TreeNode<T>[] {
  const taken = new Set<string>();
  const tagged = rows.map((row, index) => {
    let id = text(row.id);
    if (id === "" || taken.has(id)) id = `\u0000${index}`;
    else taken.add(id);
    return { row, id };
  });
  const byId = new Map(tagged.map((item) => [item.id, item]));
  const children = new Map<string, { row: T; id: string }[]>();
  const roots: { row: T; id: string }[] = [];
  for (const item of tagged) {
    const parent = text(item.row.parent);
    if (parent !== "" && parent !== item.id && byId.has(parent)) {
      const list = children.get(parent);
      if (list) list.push(item);
      else children.set(parent, [item]);
    } else roots.push(item);
  }
  const seen = new Set<string>();
  const build = (
    item: { row: T; id: string },
    stack: Set<string>,
  ): TreeNode<T> | undefined => {
    if (stack.has(item.id) || seen.has(item.id)) return undefined;
    seen.add(item.id);
    stack.add(item.id);
    const node: TreeNode<T> = { row: item.row, id: item.id, children: [] };
    for (const child of children.get(item.id) ?? []) {
      const built = build(child, stack);
      if (built) node.children.push(built);
    }
    stack.delete(item.id);
    return node;
  };
  const nodes: TreeNode<T>[] = [];
  const place = (item: { row: T; id: string }) => {
    const built = build(item, new Set());
    if (built) nodes.push(built);
  };
  for (const item of roots) place(item);
  for (const item of tagged) {
    if (!seen.has(item.id)) place(item);
  }
  return nodes;
}

/** An expanded row shows its children. A collapsed row hides every descendant. */
export function visible<T>(
  nodes: readonly TreeNode<T>[],
  collapsed: ReadonlySet<string>,
): Placed<T>[] {
  const out: Placed<T>[] = [];
  const walk = (list: readonly TreeNode<T>[], depth: number) => {
    for (const node of list) {
      out.push({ node, depth });
      if (!collapsed.has(node.id)) walk(node.children, depth + 1);
    }
  };
  walk(nodes, 0);
  return out;
}
