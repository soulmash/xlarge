//! A published page, as HTML (spec 179). Nothing here needs a script to be read.
//! Rich text is cleaned again on the way out, so a row written another way
//! cannot put a script on the page. The three themes are CSS variables. The
//! one typeface is a file this server serves (`/fonts/site.woff2`); a page
//! never asks a font service for another.

mod blog;
mod commerce;
mod directory;
mod events;
mod forum;
mod mail;
mod page;
mod product;
mod shared;
mod shop;

pub use blog::{blog_column, blog_list, blog_post};
pub use commerce::{CheckoutLine, CheckoutPage, checkout, compare, optional_offer, terms_page};
pub use directory::{ResellerShown, job_list, job_page, reseller_list, reseller_page};
pub use events::{
    AgendaLine, AgendaQuestion, AgendaSpeaker, BoothLine, EventOffer, EventTickets, SponsorLine,
    event_pass, event_tickets,
};
pub use forum::{forum_board, forum_list, forum_thread};
pub use mail::mail_document;
pub use page::{captcha_question, newsletter_done, newsletter_gate, page, page_chrome};
pub use product::{WishMark, product_page, shop_one, wish_list};
pub use shared::{lira, word};
pub use shop::{CataloguePage, catalogue_page, category_page, shop_list};

pub(crate) use events::live_link;
