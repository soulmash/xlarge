//! What another module may ask of this one (contract rule 10).
//!
//! The public site lists announced events, the tickets on sale, and registers
//! a visitor. The statements that write the tables stay in this module.

pub use crate::agenda::row as event;
pub use crate::booths::{
    BoothList, add_spot, book, claim, list_html as booths_html, listed, spots,
};
pub use crate::exhibit::{
    ExhibitorCard, ExhibitorIndex, add_booth, add_sponsor, booths, card, card_html, describe,
    index, index_html, sponsors,
};
pub use crate::listing::{PublicEvent, list_html, upcoming};
pub use crate::model::{
    BookAsk, BoothBooking, BoothSpot, BoothType, EventQuestion, EventRow, ExhibitorChange,
    GivenAnswer, NewBooth, NewBoothSpot, NewQuestion, NewSession, NewSponsor, QuestionRow,
    Registering, Registration, RegistrationAnswer, Session, SessionRow, Speaker, Sponsor,
};
pub use crate::questions::{add as add_question, answers_of, of_event as questions};
pub use crate::quiz::{Counted, QuizAsk, QuizSheet, attend_wired, attendance_of, sheet};
pub use crate::sessions::{add as add_session, of_event as sessions, on_air, when_of};
pub use crate::tickets::{
    by_code, cancel, confirm, on_sale, pending_before, register, register_answered, registration,
    remember_payment, ticket_type,
};
