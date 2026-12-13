//! The forums a visitor reads: the list, one board and its questions, and
//! one question with its answers and the forms a customer uses.

use maud::{Markup, html};

use super::shared::{frame, word};

/// The forums a visitor may open.
pub fn forum_list(theme: &str, language: &str, forums: &[crate::model::Forum]) -> String {
    let title = word(language, "website.forum.title");
    let empty = word(language, "website.forum.empty");
    frame(
        theme,
        language,
        &title,
        None,
        None,
        html! {
            h1 { (title) }
            @if forums.is_empty() {
                p { (empty) }
            } @else {
                ul {
                    @for forum in forums {
                        li {
                            a href=(format!("/forum/{}", forum.slug)) { (forum.name) }
                            @if let Some(text) = &forum.description {
                                p { (text) }
                            }
                        }
                    }
                }
            }
        },
    )
}

/// One forum, its questions, and the form a portal customer uses to ask.
pub fn forum_board(
    theme: &str,
    language: &str,
    board: &crate::model::ForumBoard,
    session: Option<&str>,
) -> String {
    let title = &board.forum.name;
    let empty = word(language, "website.forum.empty");
    let back = word(language, "website.forum.title");
    let score = word(language, "website.forum.score");
    let replies = word(language, "website.forum.replies");
    let action = format!("/forum/{}", board.forum.slug);
    frame(
        theme,
        language,
        title,
        board.forum.description.as_deref(),
        None,
        html! {
            p { a href="/forum" { (back) } }
            h1 { (title) }
            @if let Some(text) = &board.forum.description {
                p { (text) }
            }
            form method="get" action=(action) {
                label { (word(language, "website.forum.tag")) input name="tag" type="text"; }
                button type="submit" { (word(language, "website.forum.filter")) }
            }
            @if board.questions.is_empty() {
                p { (empty) }
            } @else {
                ul {
                    @for line in &board.questions {
                        li {
                            a href=(format!("/forum/{}/{}", board.forum.slug, line.slug)) { (line.title) }
                            @for tag in &line.tags {
                                a href=(format!("/forum/{}?tag={}", board.forum.slug, tag)) { "#" (tag) " " }
                            }
                            p { (score) " " (line.score) }
                            p { (replies) " " (line.replies) }
                        }
                    }
                }
            }
            @if let Some(session) = session {
                form method="post" action=(action) {
                    input type="hidden" name="session" value=(session);
                    input type="hidden" name="intent" value="ask";
                    label { (word(language, "website.forum.heading")) input name="title" type="text" required; }
                    label { (word(language, "website.forum.message")) textarea name="body" rows="5" {} }
                    label { (word(language, "website.forum.tags")) input name="tags" type="text"; }
                    button type="submit" { (word(language, "website.forum.ask")) }
                }
            }
        },
    )
}

/// One question, its answers, and the forms a portal customer uses.
pub fn forum_thread(
    theme: &str,
    language: &str,
    thread: &crate::model::ForumThread,
    session: Option<&str>,
) -> String {
    let back = &thread.forum_name;
    let score = word(language, "website.forum.score");
    let accepted = word(language, "website.forum.accepted");
    let action = format!("/forum/{}/{}", thread.forum_slug, thread.question_slug);
    frame(
        theme,
        language,
        &thread.title,
        None,
        None,
        html! {
            p { a href=(format!("/forum/{}", thread.forum_slug)) { (back) } }
            h1 { (thread.title) }
            @for tag in &thread.tags {
                a href=(format!("/forum/{}?tag={}", thread.forum_slug, tag)) { "#" (tag) " " }
            }
            p { (thread.body) }
            p { (score) " " (thread.score) }
            @if let Some(session) = session {
                (vote_forms(language, &action, session, "question", &thread.question_id))
                form method="post" action=(action) {
                    input type="hidden" name="session" value=(session);
                    input type="hidden" name="intent" value="reply";
                    label { (word(language, "website.forum.message")) textarea name="body" rows="5" {} }
                    button type="submit" { (word(language, "website.forum.reply")) }
                }
            }
            ul {
                @for answer in &thread.answers {
                    li {
                        @if answer.accepted {
                            p { (accepted) }
                        }
                        p { (answer.body) }
                        p { (score) " " (answer.score) }
                        @if let Some(session) = session {
                            (vote_forms(language, &action, session, "answer", &answer.id))
                            @if thread.mine && !answer.accepted {
                                form method="post" action=(action) {
                                    input type="hidden" name="session" value=(session);
                                    input type="hidden" name="intent" value="accept";
                                    input type="hidden" name="answer" value=(&answer.id);
                                    input type="hidden" name="version" value=(thread.version);
                                    button type="submit" { (word(language, "website.forum.accept")) }
                                }
                            }
                        }
                    }
                }
            }
        },
    )
}

fn vote_forms(language: &str, action: &str, session: &str, kind: &str, target: &str) -> Markup {
    let up = word(language, "website.forum.up");
    let down = word(language, "website.forum.down");
    html! {
        form method="post" action=(action) {
            input type="hidden" name="session" value=(session);
            input type="hidden" name="intent" value="up";
            input type="hidden" name="kind" value=(kind);
            input type="hidden" name="target" value=(target);
            button type="submit" { (up) }
        }
        form method="post" action=(action) {
            input type="hidden" name="session" value=(session);
            input type="hidden" name="intent" value="down";
            input type="hidden" name="kind" value=(kind);
            input type="hidden" name="target" value=(target);
            button type="submit" { (down) }
        }
    }
}
