// Where the server is (spec 073).
//
// The client is served by the server it talks to, so a path such as
// `/api/v1/action` is on its own origin, and that is the default. A client
// bundled inside a mobile app has an origin of its
// own, `capacitor://localhost`, where that path reaches nothing, so it is
// built with the server's address: `VITE_DOOR=https://xl.example.com`.
//
// Every call to the server is made through `toServer`: a source check
// (`a_client_call_reaches_the_server_through_its_door` in
// `platform/tests/source.rs`) fails on a server path written anywhere else.
// The session is a bearer the client keeps and sends as `Authorization`,
// never a cookie: a door that answers an app's origin over CORS sends no
// credentials, and a picture is fetched with the bearer and shown from memory.

const configured = ((import.meta.env.VITE_DOOR as string | undefined) ?? "").trim();

/** The door's address with no trailing slash, or "" for this page's own. */
export const DOOR = configured.replace(/\/+$/, "");

/** A path on the server, as an address the client can call from wherever it runs. */
export function toServer(path: string): string {
  return `${DOOR}${path}`;
}

/** The address a person would open: the door's, or this page's own. */
export function serverOrigin(): string {
  return DOOR || window.location.origin;
}
