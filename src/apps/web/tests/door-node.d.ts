// The web client's typecheck lists only the Vite types. The journey walk
// stands a hosted door up in this process. These are the calls it makes.

declare module "node:child_process" {
  export interface DoorChild {
    exitCode: number | null;
    stdout: DoorStream;
    stderr: DoorStream;
    kill(signal?: string): boolean;
    once(event: "exit", listener: () => void): void;
    on(event: "error", listener: (error: Error) => void): void;
  }
  export interface DoorStream {
    setEncoding(encoding: "utf8"): void;
    on(event: "data", listener: (chunk: string) => void): void;
  }
  export function spawn(
    command: string,
    args: string[],
    options: { cwd: string; env: Record<string, string>; stdio: ["ignore", "pipe", "pipe"] },
  ): DoorChild;
}

declare module "node:fs" {
  export function mkdtempSync(prefix: string): string;
  export function rmSync(path: string, options?: { recursive?: boolean; force?: boolean }): void;
}

declare module "node:http" {
  export interface DoorResponse {
    statusCode?: number;
    headers: { [key: string]: string | string[] | undefined };
    setEncoding(encoding: "utf8"): void;
    on(event: "data", listener: (chunk: string) => void): void;
    on(event: "end", listener: () => void): void;
  }
  export interface DoorRequest {
    setTimeout(ms: number, listener: () => void): void;
    destroy(error?: Error): void;
    on(event: "error", listener: (error: Error) => void): void;
    write(chunk: string): void;
    end(): void;
  }
  export function request(
    options: {
      agent: false;
      hostname: string;
      port: number;
      path: string;
      method: string;
      headers: Record<string, string>;
    },
    listener: (res: DoorResponse) => void,
  ): DoorRequest;
}

declare module "node:os" {
  export function tmpdir(): string;
}

declare module "node:url" {
  export function fileURLToPath(url: string): string;
}
