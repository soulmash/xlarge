# XML-RPC

The XML-RPC external API that existing ERP client libraries speak, on the same door as `POST /api/v1/action` (spec 195).

| | |
|---|---|
| `POST /xmlrpc/2/common` | `version`, `authenticate` |
| `POST /xmlrpc/2/object` | `execute_kw` |

`version` needs no workspace. It answers `server_version` (`0.1.0`), `server_serie` (`0.1`) and `protocol_version` (`1`).

`authenticate(db, login, password, env)` takes an API key in `password`. The key starts with `xl_`. A password is answered `false` and is never looked up. `login` is the person's e-mail, compared without regard to case. A bad key, a disabled person, or any other 401 is `false`. Anything else is a fault. When `db` is not empty it has to be the workspace the host names (ADR 0026). The answer on success is that person's id, which `execute_kw` takes back as `uid`.

`execute_kw(db, uid, password, model, method, args, kwargs)` is the same key. `uid` has to be the key's person (`xmlrpc.not_the_key_s_user` otherwise). A password-shaped secret is `identity.no_session` and opens nothing.

| method | action | notes |
|---|---|---|
| `search_read` | `{model}.list` | kwargs are the action's input. A domain `[['name','ilike',word]]` or `=` on `name` or `query` sets `query`. |
| `read` | `{model}.get` | once per id |
| `create` | `{model}.create` | one record, or an array of them |
| `write` | `{model}.update` | once per id, the values plus `id`. Several ids answer `true`. |
| `unlink` | `{model}.archive`, or `{model}.delete` when the module has no archive | several ids answer `true` |

`model` is lower-case words separated by dots (`partners`, `res.partner`). The answer is the action's own JSON, not the record list of the system those clients were written for. A refusal is that action's own code, in a fault: `faultString` is the code, `faultCode` is its HTTP status, and the response is 200. The door's guard and the optional rate limit count `/xmlrpc/` the way they count `/api/`, and those refusals stay JSON.

A body is at most 1 MiB. A `<!` (doctype, entity, comment, CDATA) is refused. An entity is decoded once (`lt`, `gt`, `amp`, `quot`, `apos`, and `&#` / `&#x`) and never read as markup again. A double keeps the digits it was given, so money is not a float. `base64` is passed through as text.
