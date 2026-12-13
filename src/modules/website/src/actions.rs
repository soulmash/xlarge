//! What a caller may do with the website (spec 179).

use xlarge_platform::db::{Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::page::{Cursor, Listing, Page as PageQuery};
use xlarge_platform::registry::{ActionDef, ActionKind, SubjectDef};
use xlarge_platform::site_host::Hosts;

use crate::blog;
use crate::cart;
use crate::collect;
use crate::delivery;
use crate::forum;
use crate::jobs;
use crate::mail;
use crate::model::{
    AcceptAnswer, Ask, At, Block, BlockInput, BlocksSave, BlogChange, ById, CategoryChange,
    CollectChoiceInput, CommentChange, DeliveryChange, DomainRecord, Filter, ForumBallot,
    ForumChange, ListingChange, MailChange, MailDraft, MailThemeAsk, MenuItem, MenuSave,
    ModeratePost, NewBlog, NewCategory, NewDelivery, NewForum, NewListing, NewMail, NewPage,
    NewPickup, NewPost, NewPosting, NewTag, OfOrder, Page, PageChange, PartnerSave, PickupChange,
    PostChange, PostingChange, Redirect, RedirectSave, ReferenceSave, Reply, Site, SiteChange,
    TagChange, WishTarget,
};
use crate::profile;
use crate::shop;
use crate::showcase;
use crate::stock_notice;
use crate::wish;

mod blocks;
mod defs_forum;
mod defs_more;
mod defs_pages;
mod defs_settings;
mod defs_shop;
mod defs_wishes;
mod menu;
mod page;
mod redirects;
mod site;
mod subjects;

pub use blocks::{blocks_of, save_blocks};
pub(crate) use blocks::{check_block, stored_body};
pub use menu::{menu, save_menu};
pub use page::{archive, create, get, list, restore, update};
pub use redirects::{redirects, save_redirects};
pub use site::{save_site, site};
pub use subjects::SUBJECTS;

const PAGE_FIELDS: &str = "record::id(id) AS id, slug, title, description, canonical, hreflang, \
     published, noindex ?? false AS noindex, archived, version";

const SITE_FIELDS: &str = "record::id(id) AS id, title, description, domain, domain_verified, \
     NONE AS domain_record, theme, cookies_bar ?? false AS cookies_bar, favicon ?? NONE AS favicon, \
     head_code ?? NONE AS head_code, footer_code ?? NONE AS footer_code, archived, version";

/// The block kinds the page can show. The editor offers these and no others,
/// and the renderer draws these and nothing else.
pub(crate) const KINDS: &[&str] = &[
    "heading",
    "richText",
    "image",
    "productGrid",
    "form",
    "subscribe",
];

fn stale_or_gone(id: &str) -> AppError {
    AppError::new("website.stale")
        .with("id", id)
        .on_field("version")
}

fn out(value: impl serde::Serialize) -> Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|_| AppError::internal("action.bad_output"))
}

pub fn definitions() -> Vec<ActionDef> {
    let mut all = Vec::new();
    all.extend(defs_pages::definitions());
    all.extend(defs_shop::definitions());
    all.extend(defs_wishes::definitions());
    all.extend(defs_forum::definitions());
    all.extend(defs_more::definitions());
    all.extend(defs_settings::definitions());
    all
}
