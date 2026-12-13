/** A list with a parent nests only the rows it already holds, and a collapse hides the descendants. */
const { tree, visible } = await import("../src/hierarchy.ts");

const rows = [
  { id: "a", name: "Ada", parent: null },
  { id: "b", name: "Bea", parent: "a" },
  { id: "c", name: "Cem", parent: "b" },
  { id: "d", name: "Deniz", parent: "missing" },
];

const nodes = tree(rows);
const ids = (placed) => placed.map((item) => item.node.id).join(",");
const depths = (placed) => placed.map((item) => item.depth).join(",");

const open = visible(nodes, new Set());
if (ids(open) !== "a,b,c,d") throw new Error(`open order ${ids(open)}`);
if (depths(open) !== "0,1,2,0") throw new Error(`open depths ${depths(open)}`);
if (open.length !== rows.length) throw new Error("the tree invented a row");

const folded = visible(nodes, new Set(["a"]));
if (ids(folded) !== "a,d") throw new Error(`folding a hides b and c, got ${ids(folded)}`);

const childFolded = visible(nodes, new Set(["b"]));
if (ids(childFolded) !== "a,b,d") throw new Error(`folding b hides c, got ${ids(childFolded)}`);

const cycle = tree([
  { id: "x", parent: "y" },
  { id: "y", parent: "x" },
]);
const cycled = visible(cycle, new Set());
if (ids(cycled) !== "x,y") throw new Error(`a cycle is shown once, got ${ids(cycled)}`);
if (cycled.length !== 2) throw new Error("a cycle walked forever");

console.log("a list with a parent nests what it already holds and a collapse hides the children");
