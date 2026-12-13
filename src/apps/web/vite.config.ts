import { defineConfig } from "vite";
import solid from "@solidjs/vite-plugin";
import tailwindcss from "@tailwindcss/vite";

export default defineConfig({
  plugins: [solid(), tailwindcss()],
  server: {
    // Bind IPv4 explicitly. Vite's default resolves to ::1 only, so a tool that
    // asks for 127.0.0.1, which is most of them, gets no answer and reports a
    // timeout that says nothing about the cause.
    host: "127.0.0.1",
    port: 1420,
    strictPort: true,
    // The server is the only source of screens, so everything under /api goes
    // to it. There is no second copy of the product's logic here.
    // The same port the browser tests start the server on, for the same reason
    // it is settable there: 3001 is not ours and something else may have it.
    // The API, and a workspace's door for agents outside (spec 036): its
    // OAuth metadata, sign-in and token, and MCP. The card callback too
    // (spec 171): iyzico posts it to the public address, which in a walk
    // is this client.
    proxy: Object.fromEntries(
      ["/api", "/oauth", "/.well-known", "/mcp", "/pay"].map((path) => [
        path,
        `http://127.0.0.1:${process.env.XLARGE_E2E_PORT ?? "3001"}`,
      ]),
    ),
  },
});
