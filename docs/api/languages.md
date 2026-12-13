# Languages

The languages this build knows are one file, `src/platform/languages.toml`
(spec 210). The server reads it three ways, and publishes it.

## `GET /api/v1/languages`

Anonymous, the same for every workspace, and answered with
`Cache-Control: public, max-age=3600`, as a page's words are. A client reads
it before anybody signs in, to offer a language. The door's guard does not
count it, as it does not count `/api/v1/i18n/`.

```json
{
  "languages": [
    { "tag": "en", "endonym": "English", "direction": "ltr", "status": "shipped" },
    { "tag": "tr", "endonym": "Türkçe", "direction": "ltr", "status": "shipped" },
    { "tag": "de", "endonym": "Deutsch", "direction": "ltr", "status": "shipped" }
  ]
}
```

| Field | |
|---|---|
| `tag` | the BCP 47 tag, the same one `GET /api/v1/i18n/{language}` and `x-xl-language` take |
| `endonym` | the language's name in itself, as a picker shows it |
| `direction` | `ltr` or `rtl`, for `<html dir>` |
| `status` | `shipped` (complete and reviewed) or `beta` |

The list is in the file's order. Today it is the three shipped languages.

## Which language a request is answered in

A request with a session of one of the workspace's people is answered by
`xlarge_platform::i18n::negotiate_signed_in` (spec 210, Design 3):

1. The person's own language (`app_user.language`), when they chose one.
2. The workspace's language (`workspace_setting:the`), when its owner
   chose one.
3. The device, as below.

A stranger (sign-in screens, public pages), a customer following their
portal link and a guest at a table are not the workspace's people: the
device alone decides for them. The device's order is
`xlarge_platform::i18n::negotiate`, in one place:

1. `x-xl-language`, the language the client says it is reading. The API
   reads it; a page a browser opens (a site, the chat, a form) does not.
2. `Accept-Language`, highest q-value first, in its own order where two tie.
   `q=0` is a language the reader refuses.
3. `en`.

Each tag is matched whole, in any case and with `_` read as `-`, then with
its last subtag cut: `de-CH` is `de` while the registry has no `de-CH`. A
stored choice is resolved the same way, so a tag a later registry no longer
has falls to the nearest one it does, and one it cannot place at all is
passed over for the next step.

## A person's language and the workspace's

Both are optional. A person or a workspace from before identity schema 100
has none, and reads as before, by the device.

| Field | Where | Set by |
|---|---|---|
| `language` | the person (`app_user`), shown on a person as `language` when set | `auth.set_language`, the person themselves (`auth.own`), on their own account only |
| `language` | the workspace's settings (`workspace_setting:the`) | `tenant.set_language`, the owner (`tenant.admin`) |

Each action takes `{ "language": "<tag>" }` and nothing else; `null` or no
`language` clears it. The tag must be one the registry has, whole (`de`,
any case; not `de-CH` while only `de` is listed): anything else is refused
with `auth.language.unknown` or `tenant.language.unknown` on the
`language` field and is never stored. `auth.language` answers
`{ "person": <tag or null>, "workspace": <tag or null> }`. Both fields
travel in a takeout and come back with a restore. Deleting an account clears
its language with its name.

Mail is not written in a person's language yet: `in_every_language` callers
still write every shipped language (a later step of spec 210).

## A word a language lacks

A code is looked up along its language's chain: the language, its `parent`,
that one's parent, and `en` last. A word missing in `pt-BR` comes from `pt`,
then from `en`, never from a language off the chain.

## The file

Each `[[language]]` has a `tag`, an `endonym`, a `direction`, its CLDR
`plurals` (with `other`), an optional `parent` (absent is `en`) and a
`status`. `in_every_language` is the order a mail written in every shipped
language puts them in. A malformed entry, a tag written twice, a parent the
file does not name, or a circle of parents stops the build.
`xlarge_platform::i18n::LANGUAGES` is the shipped tags, written from the file
at build time.
