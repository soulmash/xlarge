//! The screen vocabulary: our A2UI component catalog, and the messages that
//! carry a screen to a client.
//!
//! A2UI is the only wire format (decision board), at 1.0, which is the current
//! specification. Its standard catalog is
//! eighteen components meant for conversation, and an ERP needs a table with
//! paging before it needs an audio player, so we publish our own catalog. The
//! protocol allows exactly that: a renderer advertises the catalog ids it
//! supports, the agent or the server names one when it opens a surface.
//!
//! Both kinds of screen travel this way: the deterministic ones the server
//! builds from a module's `surfaces/` files, with no model involved, and the
//! generated ones an agent composes. A client cannot tell them apart, and does
//! not need to.

pub mod apps;
pub mod surface;

pub use surface::{ComponentDef, SurfaceDef};

use serde::{Deserialize, Serialize};

/// The protocol version every message carries, pinned here and nowhere else:
/// when the specification moves, this file and its TypeScript twin are what
/// change.
///
/// The published specification is 1.0. The string on the wire is `1.0`, not
/// `v1.0` and not `v0.9.1`. What is here is checked against their own schema
/// by `tests/conformance.rs`, so the day this string moves, the shape has to
/// move with it or the tests say so.
pub const PROTOCOL_VERSION: &str = "1.0";

/// The media type of an A2UI message, since v0.9.1 and still in 1.0. The door
/// still reads `application/json`, which is what a script sends. The web client
/// names this one, and `tests/the_client_speaks_the_catalogs_words.rs` keeps
/// the two copies the same.
pub const MEDIA_TYPE: &str = "application/a2ui+json";

/// The catalog this version of the product speaks. Renderers advertise it in
/// `rendererCapabilities.supportedCatalogIds`, and the server names it when it
/// opens a surface. A catalog id is ours; the protocol version is A2UI's.
pub const CATALOG_ID: &str = "tech.yerly.xlarge/v1";

/// That catalog, as an A2UI 1.0 catalog definition (spec 208): every
/// component, every property it takes, and which of those read the data model.
/// A renderer that is not ours learns the vocabulary from it, the conformance
/// test validates every screen against it, and `binds` reads it — so what the
/// file says binds is exactly what the wire sends as `{"@path": …}`.
pub const CATALOG: &str = include_str!("../catalog.json");

/// The id of the component a surface is drawn from. A2UI 1.0 requires one
/// component of a surface to be called this, and the tree hangs from it.
pub const ROOT: &str = "root";

/// The common types a catalogued property names when it reads the data model:
/// a bare binding, or a value that may be a literal or a binding.
const BINDING_TYPES: [&str; 6] = [
    "DataBinding",
    "DynamicValue",
    "DynamicString",
    "DynamicNumber",
    "DynamicBoolean",
    "DynamicStringList",
];

static BINDINGS: std::sync::LazyLock<
    std::collections::HashMap<String, std::collections::HashSet<String>>,
> = std::sync::LazyLock::new(|| {
    let catalog: serde_json::Value =
        serde_json::from_str(CATALOG).expect("the committed catalog is json");
    let mut bindings = std::collections::HashMap::new();
    if let Some(components) = catalog["components"].as_object() {
        for (name, schema) in components {
            let reads: std::collections::HashSet<String> = schema["properties"]
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(_, property)| {
                    property["$ref"].as_str().is_some_and(|target| {
                        BINDING_TYPES
                            .iter()
                            .any(|kind| target.ends_with(&format!("/$defs/{kind}")))
                    })
                })
                .map(|(key, _)| key.clone())
                .collect();
            bindings.insert(name.clone(), reads);
        }
    }
    bindings
});

/// Whether a component's property (camel case, as the wire spells it) reads
/// the data model, by the catalog's own word. A string such a property holds
/// that starts with `/` is a JSON Pointer and crosses as `{"@path": …}`.
pub fn binds(component: &str, property: &str) -> bool {
    BINDINGS
        .get(component)
        .is_some_and(|reads| reads.contains(property))
}

/// What marks a name as a screen rather than an action.
///
/// `partners.list` is an action that answers with rows; `screen:partners.list`
/// is a screen that answers with messages. They were one name until a test
/// asked for the rows and was handed a table to draw. Opening a screen is still
/// an action like any other, but a caller now says which of the two it means,
/// and an agent reading the action list is never offered a screen by mistake.
pub const SCREEN: &str = "screen:";

/// The screen a name asks for, if it asks for one.
pub fn screen_of(action: &str) -> Option<&str> {
    action.strip_prefix(SCREEN)
}

/// What marks a name as a file to take away rather than an action or a screen.
///
/// `export:repair.label?shape=label` is the label screen's rows, as
/// labels. The browser asks the export route for it with the session's own
/// token, in the reader's language, and a screen about one record passes that
/// record along — so the button that prints a repair's label is a button like
/// any other, and a test can tell a dead one from a live one.
pub const EXPORT: &str = "export:";

/// The screen and the shape a name asks to take away, if it asks for one.
/// What follows the shape — `&table=analysts`, which of a screen's several
/// tables a comma-separated file takes (spec 038) — is the export route's.
pub fn export_of(action: &str) -> Option<(&str, &str)> {
    let (screen, rest) = action.strip_prefix(EXPORT)?.split_once("?shape=")?;
    Some((screen, rest.split('&').next().unwrap_or(rest)))
}

/// Where a screen says that a list has more rows than it sent.
///
/// A key of the data model, beside the rows: `/_more/<rows key>` holds the
/// action that filled the list, the input it was called with, and the opaque
/// cursor the last page ended on. The client asks that same action for the
/// next page and appends. It is still not a query: the screen names an action
/// a button could name, and the cursor is the server's to read — the client
/// hands it back exactly as it was given.
///
/// The underscore keeps it out of the way of a module's own key, which cannot
/// begin with one.
pub const MORE: &str = "_more";

/// Where a screen that follows its record says what to follow (spec 032):
/// `/_follow` holds the record, as `table:id`, and the read the screen reads
/// it with. The client opens the follow stream with them and reads the screen
/// again whenever it is told the record changed.
pub const FOLLOW: &str = "_follow";

/// Where a screen read for a period says which (spec 038): `/_period` holds
/// the period it was read for — its preset, its first and last days, and the
/// days of the period of the same length before — for the screen's own
/// choice of period to show and to change.
pub const PERIOD: &str = "_period";

/// An `after` that goes back to the screen this one was opened from, through
/// the history every screen opened writes (spec 078), rather than to a screen
/// named here (spec 080). The platform's session screen ends a session and
/// goes back: a product that serves its people's sessions on a screen of its
/// own, and not `auth.account`, was sent to a screen it does not have.
pub const BACK: &str = "back";

/// Catalog v0: what the decision spike proves. Anything an ERP screen needs
/// beyond this is added deliberately, with a renderer test for each component.
pub mod component {
    pub const CARD: &str = "Card";
    pub const TEXT: &str = "Text";
    pub const TABLE: &str = "Table";
    pub const FORM: &str = "Form";
    pub const FIELD: &str = "Field";
    pub const BUTTON: &str = "Button";
    pub const TOAST: &str = "Toast";

    // Version 1 adds what a real screen needs beyond the spike. Each of these
    // is here because a screen in this product wants it, not because a
    // component library has one: a renderer that has to draw six things well
    // beats one that draws thirty badly.

    /// One record, read: labelled values rather than a row in a table.
    ///
    /// A detail that names `update` is corrected where it is read (spec 009):
    /// a row's `edit` is the box a form field of that kind would be, a click on
    /// the value opens it, and the value is saved alone, with the record's id
    /// and the version the screen read, through that action.
    pub const DETAIL: &str = "Detail";
    /// A number worth looking at on its own, with what it means under it.
    pub const METRIC: &str = "Metric";
    /// A form in steps, for work nobody can hold in their head at once.
    pub const WIZARD: &str = "Wizard";
    /// A question before something that cannot be undone.
    pub const CONFIRM: &str = "Confirm";
    /// A friendly wall: what a person may not do, and who can help.
    pub const REFUSAL: &str = "Refusal";
    /// Blocks side by side (spec 007): a record's details beside the work on
    /// it, as the previous panel's detail pages were laid out. `widths` are
    /// shares, one per child; on a narrow screen they stack.
    pub const COLUMNS: &str = "Columns";
    /// A picture, or several: the attachment id (or the list of ids) the data
    /// model holds at `src`, each fetched through the files route with the
    /// session's token and shown as it is. A shop's pictures on a merchant
    /// panel (Yerly, 2026-09-29) were the first screen to need one; a `file`
    /// field uploads what this shows.
    pub const IMAGE: &str = "Image";
    /// A QR code the server drew, as SVG, from where it put it in the data
    /// model (`src`): what an authenticator app scans to take a second step's
    /// secret (spec 031). Drawn as a picture, so nothing in it runs.
    pub const QR_CODE: &str = "QrCode";
    /// A cheque leaf whose fields are positioned in millimetres by the bank
    /// account's layout. `rows` holds the leaves; an optional stub is printed
    /// below each one.
    pub const CHEQUE_LEAF: &str = "ChequeLeaf";
    /// What an agent did for a request in words (spec 033), read from the
    /// answer the form beside it got (`answer`, the list's key): the model's
    /// last words, each step and how it ended, a link to the record a step
    /// made, and an action left for the person to take, which they confirm
    /// and send themselves. Drawn by the product from the answer, never by
    /// the model (ADR 0015).
    pub const STEPS: &str = "Steps";
    /// Numbers drawn (spec 038): a trend line, bars, a donut or a sparkline,
    /// of the points the data model holds at `data` — each a `label` and a
    /// `value` — drawn by the client as SVG, with the numbers readable as text
    /// for whoever cannot see it. `kind` is one of `chart::ALL`.
    pub const CHART: &str = "Chart";
    /// An ordered list a person arranges and keeps (spec 038): the items the
    /// data model holds at `items`, each shown or hidden, moved up or down
    /// with buttons or the keyboard and dragged on a computer, an item's own
    /// `fields` arranged the same way inside it, and free text typed into the
    /// items that hold some. What is arranged is the screen's draft at
    /// `field`, so a `Preview` beside it can draw it; it is kept through
    /// `save` with the version read at `version`, and `reset` puts back the
    /// default.
    pub const ARRANGE: &str = "Arrange";
    /// A document drawn from the screen's draft before it is kept (spec 038):
    /// the file `action` names (`export:<screen>?shape=pdf`), asked again a
    /// moment after each change with the draft fields `draft` names and the
    /// record the draft field `about` holds, and shown by the browser's own
    /// PDF viewer.
    pub const PREVIEW: &str = "Preview";
    /// A record's conversation (spec 077): the messages the data model holds
    /// at `rows`, oldest at the top, with what is around them at `around`
    /// (who may be told, whether it is read), a box to write in and the
    /// people to name, a message of one's own taken back. `kind` is the
    /// record's table, `screen` this very screen (where a notice about it
    /// opens), `called` the path to what the screen calls the record.
    pub const CONVERSATION: &str = "Conversation";
    /// One month of dated items (spec 111): `month` is the path to what the
    /// platform's `calendar.month` answered. A grid of weeks on a wide
    /// screen and a list by day on a narrow one, a filter by what the items
    /// are, the month before and after, and a line for each module that could
    /// not be read; each item opens its own screen about its id.
    pub const CALENDAR: &str = "Calendar";

    /// Every component the catalog defines, in the order a renderer should
    /// implement them.
    pub const ALL: [&str; 22] = [
        CARD,
        TEXT,
        TABLE,
        FORM,
        FIELD,
        BUTTON,
        TOAST,
        DETAIL,
        METRIC,
        WIZARD,
        CONFIRM,
        REFUSAL,
        COLUMNS,
        IMAGE,
        QR_CODE,
        CHEQUE_LEAF,
        STEPS,
        CHART,
        ARRANGE,
        PREVIEW,
        CONVERSATION,
        CALENDAR,
    ];
}

/// The icons a menu entry or a component may name (spec 007).
///
/// Named by what they show, not by what they are for, and drawn by the client
/// (`src/apps/web/src/icons.tsx`), which has a drawing for each: a module says
/// `icon = "test-tube"` and knows nothing of how it is drawn. A name outside
/// this list is refused where a surface is validated and where a manifest is
/// checked, so it is found in a module's own tests rather than as a gap in the
/// menu. The client's copy is kept the same by
/// `tests/the_client_speaks_the_catalogs_words.rs`.
pub mod icon {
    pub const ALL: [&str; 66] = [
        "alarm-clock",
        "ban",
        "bell",
        "book-open",
        "book-user",
        "briefcase",
        "building",
        "calendar",
        "calendar-clock",
        "check",
        "check-circle",
        "chevron-down",
        "chevron-right",
        "chevron-up",
        "circle",
        "clipboard-list",
        "cpu",
        "dashboard",
        "download",
        "droplet",
        "file-text",
        "flask",
        "gauge",
        "grip-vertical",
        "history",
        "house",
        "id-card",
        "inbox",
        "key",
        "layers",
        "link",
        "list-checks",
        "lock",
        "log-out",
        "map-pin",
        "menu",
        "message-circle",
        "microscope",
        "monitor",
        "moon",
        "move",
        "network",
        "notebook",
        "package",
        "package-minus",
        "panels",
        "plus",
        "printer",
        "ruler",
        "scale",
        "scissors",
        "search",
        "settings",
        "shield-check",
        "stamp",
        "star",
        "sun",
        "test-tube",
        "trash",
        "upload",
        "user-check",
        "user-x",
        "users",
        "warehouse",
        "wrench",
        "x",
    ];
}

/// How a value is shown, and what a field is for.
///
/// A column, a detail row and a form field all say what kind of value they
/// carry, and the renderer draws it that way: a day in the workspace's
/// timezone, an amount in its currency, a number grouped for the language being
/// read. Until now the name was passed through untouched and a renderer that
/// did not know it fell back to printing the value as it came — so `format =
/// "decimal"`, which no renderer had, showed a raw `"1000.000000"` and nobody
/// was told. A name the catalog does not define is now refused where the
/// surface is validated, which is in every module's own tests.
pub mod format {
    /// As it arrived. The default, and the only one that needs no renderer.
    pub const TEXT: &str = "text";
    /// A whole count, grouped for the reader's language.
    pub const NUMBER: &str = "number";
    /// A quantity or a rate. It crosses the wire as a string, because it is a
    /// decimal and a float cannot hold one (`docs/module-contract.md` rule 13);
    /// showing it means grouping it without losing a digit.
    pub const DECIMAL: &str = "decimal";
    /// A decimal with a currency beside it.
    pub const MONEY: &str = "money";
    /// Whole minor currency units, drawn as a money amount: TRY's 1250 prints
    /// as 12.50 (spec 200). The value is an integer; the figure is major units.
    pub const KURUS: &str = "kurus";
    /// A calendar day, in the workspace's timezone (rule 15).
    pub const DATE: &str = "date";
    /// An instant, in the workspace's timezone.
    pub const DATETIME: &str = "datetime";
    /// Yes or no, drawn rather than spelled.
    pub const FLAG: &str = "flag";
    /// Two decimals read as one: the field and the one `until` names, drawn
    /// "6,5 – 9,5", "≤ 50" or "≥ 1" (spec 007). A specification's limits are
    /// one thing to a person, and two columns of which one is usually empty
    /// were two.
    pub const RANGE: &str = "range";
    /// Several values, one after another: the fields an audit entry changed.
    pub const LIST: &str = "list";
    /// A telephone number a person may call: drawn as a `tel:` link, and as
    /// text when the value is not a number (Yerly's spec 025).
    pub const TEL: &str = "tel";
    /// A telephone number in international form (`+905320000009`) a person
    /// may write to on WhatsApp: drawn as a link to `https://wa.me/<digits>`
    /// opened outside the panel, and as text when the value is not one.
    pub const WHATSAPP: &str = "whatsapp";
    /// A web address a person may open (Yerly's spec 034): drawn as a link
    /// opened outside the panel, and as text when the value is not an
    /// `https://` address.
    pub const LINK: &str = "link";
    /// A day and a month, never a year. The value is still a calendar day
    /// (`YYYY-MM-DD`); only the year is left out of what is drawn. The first
    /// screen's birthdays say which day one falls on, and the year somebody
    /// was born stays off that screen (spec 118).
    pub const MONTH_DAY: &str = "month_day";
    /// Rich text, cleaned on the server before it is stored and before it is
    /// drawn (spec 178). The client draws the cleaned HTML and nothing else.
    pub const HTML: &str = "html";

    pub const ALL: [&str; 15] = [
        TEXT, NUMBER, DECIMAL, MONEY, KURUS, DATE, DATETIME, FLAG, RANGE, LIST, TEL, WHATSAPP,
        LINK, MONTH_DAY, HTML,
    ];
}

/// A menu group's colour, and a tile's (spec 007): the previous panel's seven
/// accents. A group's is set in the shell, a tile's where the screen puts it;
/// the client has classes for exactly these.
pub mod accent {
    pub const ALL: [&str; 7] = ["blue", "teal", "rose", "indigo", "purple", "info", "slate"];
}

/// What a `Chart` draws (spec 038): a trend over time, bars side by side,
/// shares of a whole, and a trend small enough to sit in a tile.
pub mod chart {
    pub const ALL: [&str; 4] = ["line", "bars", "donut", "sparkline"];
}

/// The periods a screen may be read for (spec 038), the platform's
/// `clock::PERIODS`: the door keeps the two the same.
pub mod period {
    pub const ALL: [&str; 9] = [
        "today",
        "this_week",
        "this_month",
        "last_month",
        "this_quarter",
        "this_year",
        "last_7_days",
        "last_30_days",
        "between",
    ];
}

/// Which way a `Metric`'s change against the period before is good (spec
/// 038): up (samples reported), down (results out of specification). A
/// metric that names neither draws its change in no colour.
pub mod better {
    pub const ALL: [&str; 2] = ["up", "down"];
}

/// How a state is drawn (spec 007). A column, a detail row or a screen's
/// heading that shows a state names a tone for each of its values —
/// `tones = { received = "info", rejected = "danger" }` — and the client
/// draws a badge in it. Red only for a state that is wrong: late, refused,
/// out of specification.
pub mod tone {
    pub const ALL: [&str; 5] = ["neutral", "info", "success", "warning", "danger"];
}

/// What a form field asks for: the `input` a `Field` declares.
///
/// A `Field` carried whatever properties somebody wrote and handed them to the
/// renderer, so a field asking for a date and a field asking for a partner
/// looked the same to everything except the browser — and an `input` the
/// renderer did not know silently became a plain text box. Naming them is what
/// lets a screen be checked before a person opens it.
pub mod input {
    /// A line of text.
    pub const TEXT: &str = "text";
    /// An address. The browser checks the shape and offers the right keyboard.
    pub const EMAIL: &str = "email";
    /// Not shown while it is typed.
    pub const PASSWORD: &str = "password";
    /// Several lines.
    pub const NOTE: &str = "note";
    /// A whole count.
    pub const NUMBER: &str = "number";
    /// A decimal. It crosses the wire as a string, because a float cannot hold
    /// one (`docs/module-contract.md` rule 13), and it is typed as one.
    pub const DECIMAL: &str = "decimal";
    /// A decimal with the workspace's currency beside it.
    pub const MONEY: &str = "money";
    /// A calendar day, in the workspace's timezone (rule 15).
    pub const DATE: &str = "date";
    /// A day and a time of day, typed where the workspace is and read there by
    /// the server (`clock::instant`), never in the browser's own zone: a
    /// booking made from Berlin for a laboratory in Istanbul is for Istanbul's
    /// afternoon (spec 034). It crosses the wire as `2026-10-09T14:30`.
    pub const DATETIME: &str = "datetime";
    /// One of a named set, whose words come from the dictionary.
    pub const CHOICE: &str = "choice";
    /// Yes or no.
    pub const FLAG: &str = "flag";
    /// A row of another module's table, chosen from a list.
    ///
    /// Three things, all required: `from`, the action that lists what may be
    /// chosen; `show`, the field a person reads of each row; and `value`, the
    /// field that is stored. None has a default — a picker showing ids is one
    /// nobody can use, and a picker storing the wrong field looks exactly like
    /// one that works, until the save is refused. `from` is checked like every
    /// other action a screen names, so a picker over a module nobody built is a
    /// failing test rather than an empty dropdown.
    ///
    /// The server runs `from` and puts the rows where that module's own list
    /// would put them, before the screen goes out, and the renderer draws the
    /// dropdown from there. `products.form` picks the unit a product is counted
    /// in, which is the first screen of the product to need one — it was held
    /// out of this list until there was one, because rule 9 says a component
    /// enters the catalog with a renderer that draws it **and** a screen that
    /// uses it.
    pub const RECORD: &str = "record";
    /// Rows of another module's table, chosen together and sent as an array.
    /// The same `from`, `show` and `value` contract as `record` applies.
    pub const RECORDS: &str = "records";

    /// A file from the person's own machine.
    ///
    /// What is stored in the draft, and so what the action is sent, is the
    /// **attachment's id**: the browser puts the bytes through
    /// `POST /api/v1/files`, which is the same door `files.attach` guards, and
    /// keeps the id it answers with. A video goes to `POST /api/v1/media`
    /// instead, so the ordinary limit stays where it is (spec 168). A screen
    /// never carries bytes, so a refused save costs nothing to repeat and the
    /// file is already where the product keeps files.
    ///
    /// `accept` is what the file chooser offers, in the browser's own spelling
    /// (`.csv,text/csv`), and `retention` is the class the attachment is kept
    /// under — a spreadsheet somebody imports is `scratch`, and the import
    /// removes it when the job ends.
    pub const FILE: &str = "file";
    /// Rich text. The editor is a box of its own; what is stored is cleaned
    /// HTML (spec 178).
    pub const HTML: &str = "html";

    pub const ALL: [&str; 15] = [
        TEXT, EMAIL, PASSWORD, NOTE, NUMBER, DECIMAL, MONEY, DATE, DATETIME, CHOICE, FLAG, RECORD,
        RECORDS, FILE, HTML,
    ];
}

/// What a form field says about itself before it is sent: the `checks` a
/// `Field` declares.
///
/// Twenty-one fields carried `checks` and no renderer read them, so a name
/// left empty went to the server and came back as the schema's refusal, and a
/// check somebody misspelled was not a check at all. Each one here has a rule
/// in the client (`src/apps/web/src/checks.ts`, whose `CHECKS` in
/// `protocol.ts` a test holds to this list), and a check not in it is refused
/// where the surface is validated. The server stays the authority: what a
/// check lets through, the schema still refuses, with the same {code, field}.
pub mod check {
    /// Something was typed, in the meaning HTML's own `required` has.
    pub const REQUIRED: &str = "required";
    /// What was typed has the shape of an address. Empty is not a bad address;
    /// pair it with `required` when one must be given.
    pub const EMAIL: &str = "email";

    pub const ALL: [&str; 2] = [REQUIRED, EMAIL];
}

/// What a password manager may put into a box: the `autofill` a `Field`
/// declares, drawn as the browser's `autocomplete`.
///
/// A box was drawn with no name and no `autocomplete`, so Apple Passwords,
/// and every manager like it, offered nothing on the sign-in screen and
/// nothing for the authenticator's code on the second step (Yerly Tech,
/// 2026-10-11). Each value names what the box holds, in HTML's own spelling,
/// and goes only on the input it fits: a password on a `password` box, a
/// code on a `text` or `number` one, which the phone then types with digits.
pub mod autofill {
    /// Who is signing in: their address, on the box that asks for it.
    pub const USERNAME: &str = "username";
    /// The password somebody already has, to be filled.
    pub const CURRENT_PASSWORD: &str = "current-password";
    /// A password being chosen, which a manager offers to make and keeps.
    pub const NEW_PASSWORD: &str = "new-password";
    /// A code from an authenticator or from a message: the second step, and
    /// the code sent by e-mail.
    pub const ONE_TIME_CODE: &str = "one-time-code";

    pub const ALL: [&str; 4] = [USERNAME, CURRENT_PASSWORD, NEW_PASSWORD, ONE_TIME_CODE];

    /// The inputs each value may stand on.
    pub fn fits(value: &str) -> &'static [&'static str] {
        use crate::input::{EMAIL, NUMBER, PASSWORD, TEXT};
        match value {
            USERNAME => &[TEXT, EMAIL],
            CURRENT_PASSWORD | NEW_PASSWORD => &[PASSWORD],
            ONE_TIME_CODE => &[TEXT, NUMBER],
            _ => &[],
        }
    }
}

/// One node of a surface. A2UI keeps components in a flat list addressed by id,
/// so a server can stream them and a renderer can start drawing before the last
/// one arrives.
///
/// On the wire it is A2UI 1.0's shape (spec 208): `{"id", "component", …}`
/// with the properties beside the two, a parent's `children` listing its
/// children's ids, and a property that reads the data model as
/// `{"@path": …}`. Until then the type travelled as `componentType`, the
/// properties nested under `properties`, and a child named its `parent`,
/// which no A2UI renderer but ours could read.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Component {
    pub id: String,
    #[serde(rename = "component")]
    pub component_type: String,
    #[serde(flatten)]
    pub properties: serde_json::Map<String, serde_json::Value>,
}

impl Component {
    pub fn new(id: impl Into<String>, component_type: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            component_type: component_type.into(),
            properties: serde_json::Map::new(),
        }
    }

    pub fn prop(mut self, key: impl Into<String>, value: impl Into<serde_json::Value>) -> Self {
        self.properties.insert(key.into(), value.into());
        self
    }
}

/// What the server sends. One enum, so an unknown message is a compile error
/// here rather than a silent no-op in the browser.
/// The variants are named by their key rather than by a `type` field, because
/// that is what A2UI does: a message is `{"version": …, "createSurface": {…}}`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ServerMessage {
    /// A surface is created empty and filled by the messages that follow.
    /// 1.0 allows `components` and `dataModel` on this message and no longer
    /// has `theme`. We still send only the surface id and the catalog id.
    /// The catalog id is optional in the schema and required here: a component
    /// with no catalog, on a surface with no default catalog, is an error.
    #[serde(rename_all = "camelCase")]
    CreateSurface {
        surface_id: String,
        catalog_id: String,
    },
    #[serde(rename_all = "camelCase")]
    UpdateComponents {
        surface_id: String,
        components: Vec<Component>,
    },
    #[serde(rename_all = "camelCase")]
    UpdateDataModel {
        surface_id: String,
        path: String,
        value: serde_json::Value,
    },
    #[serde(rename_all = "camelCase")]
    DeleteSurface { surface_id: String },
}

/// One message on the wire, with the protocol version A2UI expects on every
/// frame. Wrapping rather than repeating the field in each variant keeps the
/// version in one place.
#[derive(Debug, Clone, Serialize)]
pub struct Envelope<T> {
    pub version: &'static str,
    #[serde(flatten)]
    pub message: T,
}

impl<T> Envelope<T> {
    pub fn new(message: T) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            message,
        }
    }
}

/// What a screen sends back, in the shape A2UI describes: a version and an
/// action, and nothing else at the top level.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientMessage {
    pub version: String,
    pub action: ClientAction,
}

/// A request at the action door, in either shape it may arrive in.
///
/// A renderer sends what A2UI describes: a version and an action object. An
/// agent, a script or the command line sends the action's fields plainly,
/// because a caller with no screen has no surface, no component and no event to
/// stamp. One door, two spellings, one type once it is inside.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Incoming {
    FromAScreen(ClientMessage),
    FromACaller(ClientAction),
}

impl From<Incoming> for ClientAction {
    fn from(incoming: Incoming) -> Self {
        match incoming {
            Incoming::FromAScreen(message) => message.action,
            Incoming::FromACaller(action) => action,
        }
    }
}

impl ClientMessage {
    pub fn new(action: ClientAction) -> Self {
        Self {
            version: PROTOCOL_VERSION.to_string(),
            action,
        }
    }
}

/// What the client sends back: the name of an action from the module's registry
/// and the data the screen collected. Never a query, never code.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientAction {
    /// The action's name in the registry. A2UI calls this field `name`; the
    /// older spelling is accepted because scripts, the rehearsals and anything
    /// somebody has already written use it.
    #[serde(alias = "action")]
    pub name: String,
    /// The screen the action came from, when it came from one. An agent or a
    /// script has no screen, and the API document says so by not requiring it.
    #[serde(default)]
    pub surface_id: String,
    /// Which component was pressed, and when. A2UI requires both of a renderer;
    /// nothing on this side reads either yet, and they are kept because dropping
    /// a field somebody sends is how a protocol stops being one.
    ///
    /// Optional here, because this same door is how an agent, a script and the
    /// command line call an action, and a caller with no screen has no component
    /// to name and no event to stamp. A renderer sends both, and
    /// `tests/conformance.rs` checks that what a renderer sends is what A2UI
    /// describes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_component_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<String>,
    /// What the action is given. Left out, it is an empty object rather than
    /// nothing, so an action that takes no input is not refused for being sent
    /// none.
    #[serde(default = "nothing_given")]
    pub context: serde_json::Value,
}

fn nothing_given() -> serde_json::Value {
    serde_json::Value::Object(serde_json::Map::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_download_names_its_screen_and_its_shape() {
        assert_eq!(
            export_of("export:repair.label?shape=label"),
            Some(("repair.label", "label"))
        );
        // A screen is not a download, and a download says what shape it is.
        assert_eq!(export_of("screen:repair.label"), None);
        assert_eq!(export_of("export:repair.label"), None);
        assert_eq!(
            export_of("export:accounting.profitability?shape=csv&table=lines"),
            Some(("accounting.profitability", "csv"))
        );
    }

    #[test]
    fn a_surface_is_created_empty_and_filled_by_the_message_after_it() {
        let created = Envelope::new(ServerMessage::CreateSurface {
            surface_id: "partners.list".into(),
            catalog_id: CATALOG_ID.into(),
        });
        let json = serde_json::to_string(&created).unwrap();
        assert!(json.contains("\"version\":\"1.0\""), "{json}");
        assert!(json.contains("\"createSurface\""), "{json}");
        assert!(json.contains("\"catalogId\""), "{json}");
        assert!(
            !json.contains("\"components\"") && !json.contains("\"dataModel\""),
            "a surface is created empty: {json}"
        );

        let filled = Envelope::new(ServerMessage::UpdateComponents {
            surface_id: "partners.list".into(),
            components: vec![Component::new("root", component::TABLE).prop("rows", "/partners")],
        });
        let json = serde_json::to_string(&filled).unwrap();
        assert!(json.contains("\"updateComponents\""), "{json}");
        assert!(json.contains("\"component\":\"Table\""), "{json}");
        assert!(!json.contains("\"properties\""), "{json}");
    }

    #[test]
    fn a_message_keeps_its_name_through_any_serialisation_path() {
        // Serialising through an untyped value used to lose the tag that tells
        // a renderer what it is looking at, and a screen without one is simply
        // ignored: a silent failure. Both paths are checked because the server
        // has two.
        let envelope = Envelope::new(ServerMessage::CreateSurface {
            surface_id: "partners.form".into(),
            catalog_id: CATALOG_ID.into(),
        });

        let direct = serde_json::to_string(&envelope).unwrap();
        assert!(direct.contains("\"createSurface\""), "{direct}");
        assert!(direct.contains("\"version\":\"1.0\""), "{direct}");

        let through_value = serde_json::to_value(&envelope).unwrap();
        assert!(
            through_value["createSurface"].is_object(),
            "{through_value}"
        );
        assert_eq!(through_value["version"], "1.0", "{through_value}");
    }

    #[test]
    fn an_action_carries_a_name_not_a_query() {
        let message: ClientMessage = serde_json::from_str(
            r#"{"version":"1.0","action":{"name":"partners.create","surfaceId":"partners.form","context":{"name":"Acme"}}}"#,
        )
        .unwrap();
        assert_eq!(message.action.name, "partners.create");
        assert_eq!(message.action.context["name"], "Acme");
    }
}
