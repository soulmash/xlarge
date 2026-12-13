# content_templates

Ready texts (spec 122): the workspace's texts for a kind of record — a
quote's terms, a reminder, a thank-you — each in a language, with
placeholders (`{quote.partner}`, `{today}`) a screen's box fills from the
record it is about.

| | |
|---|---|
| Edition | community |
| Group | system |
| Depends on | none; uses partners, sales, invoice, lab_samples, employees |
| Schema version | 1 |

## The rules the database keeps

- A text is for one kind of record (a partner, a quote, an order, an
  invoice, a sample, a person) and in one language; never deleted, put away;
  every write names the version it read.

## The rules the code keeps

- Its placeholders are a closed list per kind, each a field the record's
  module publishes, checked when the text is saved; `{today}` is every
  kind's.
- Filling reads the record through its module's door (`quote_words`,
  `order_words`, `invoice_words`, `sample`, `card`, `by_id`); a placeholder
  nothing fills is left as written and named in the answer.
- A box offers the texts of a kind where its screen says `ready = "<kind>"`
  (a quote's note does); the text chosen is added to what the box holds,
  for the person to read and save.

## Screens

Ready texts (by kind, searched, one written) and one ready text (corrected
in place, its placeholders named); the box's picker wherever a screen
offers it.

## Tested

`tests/rules.rs` (a placeholder of another kind refused, a partner's text
filled, a missing record's placeholders named, two workspaces),
`src/apps/server/src/content_walks.rs` (a quote's terms filled through the
door) and `src/apps/web/tests/ready-texts.spec.ts` (at a phone's width and a
laptop's).
