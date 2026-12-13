# An agent installing Yerly XL

The installer's binary on the machine is `xlarge`. The server people do not type is
`xlarge-server`. An agent drives `xlarge` through the command line, or through
`xlarge mcp` (JSON-RPC on standard input, one object per line).

## Ask the person first

Ask, and wait, before any of these:

- the install folder, the domain (or "this machine only"), the admin e-mail,
  where backups go, and the language (`en` or `tr`);
- turning on a firewall rule, a reverse proxy, or an Active Directory DNS record;
- `apply` of any plan: `install`, `backup`, `restore`, `update`, `rollback`;
- a restore, which asks twice on the command line because it replaces the data;
- the backup passphrase. It is shown once at install and is not written into
  a chat, a plan, or a config file.

A write tool returns a plan and changes nothing. The plan has an id, the
steps, what changes, what can be undone, and its risk. It expires after 15
minutes and is bound to the status it was made on. If that status changed,
make the plan again.

`apply` runs only with that plan's id and an approval: the person's yes, or a
token the person gave for that one plan. `apply` without an approval is
refused. The MCP server also has to have been started with `--allow-writes`.

Readings (`check`, `status`, `logs`, `backup_list`) need no plan.

Fleet writes (`fleet_backup`, `fleet_update`, `server_restore`) stay on the
command line. The MCP answer is the plan, and the write is not sent.

`xlarge history` is the log of applied writes: who, when, the result, and the
plan id.

## Installing

The non-interactive install, after the person has answered, is:

```
xlarge install --yes --domain erp.example.com --email admin@example.com --manifest release.json
```

Do not download a release or call a server from a test. A release is a file
the person already has, with its two signatures beside it (`release.json.sig`,
Ed25519, and `release.json.mldsa`, ML-DSA-87). `install` checks both with the
same keys and the same code as `update`, before anything is written: a missing
or forged signature on either side is refused, and so is every release while
this build carries no key (the four release keys in `src/harbor/src/update.rs`
are empty until the maintainer's key day, spec 234). `--unsigned-manifest` (over MCP,
`"unsigned_manifest": true`) installs a manifest the person built themselves
without that check; the command line prints what it skipped, and the plan's
first step says so. Pass it only when the person asks for it by name, never to
get past a refused signature.

The Docker Desktop licence threshold is not stated here. It is still to
verify, and the install docs must not invent the number.

## Bir ajan Yerly XL kurarken

Makinedeki komut `xlarge`. Kişinin yazmadığı sunucu `xlarge-server`.

Yazmadan önce sorulur: kurulum klasörü, alan adı, yönetici e-postası, yedeklerin
gideceği yer ve dil. Bir yazma aracı plan döndürür ve hiçbir şeyi değiştirmez.
`apply`, plan kimliği ve kişinin onayı (evet, ya da o tek plan için verdiği
belirteç) olmadan reddedilir. Plan 15 dakika sonra düşer; durum değiştiyse
yeniden hazırlanır. Yedek parolası sohbete, plana veya ayar dosyasına yazılmaz.
`xlarge history` uygulanan yazmaları tutar: kim, ne zaman, sonuç ve plan kimliği.
