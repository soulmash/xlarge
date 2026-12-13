//! A blog as a visitor reads it: the blogs, one blog and its posts, and one
//! post with its comments and the form that leaves a new one.

use maud::{PreEscaped, html};

use super::page::captcha_question;
use super::shared::{frame, word};

/// The blogs a visitor may open.
pub fn blog_list(theme: &str, language: &str, blogs: &[crate::model::Blog]) -> String {
    let title = word(language, "website.blog.title");
    let empty = word(language, "website.blog.empty");
    frame(
        theme,
        language,
        &title,
        None,
        None,
        html! {
            h1 { (title) }
            @if blogs.is_empty() {
                p { (empty) }
            } @else {
                ul {
                    @for blog in blogs {
                        li {
                            a href=(format!("/blog/{}", blog.slug)) { (blog.name) }
                            @if let Some(text) = &blog.description {
                                p { (text) }
                            }
                        }
                    }
                }
            }
        },
    )
}

/// One blog and its published posts. A draft is not in `posts`.
pub fn blog_column(
    theme: &str,
    language: &str,
    blog: &crate::model::Blog,
    posts: &[crate::model::Post],
) -> String {
    let title = &blog.name;
    let empty = word(language, "website.blog.empty");
    let back = word(language, "website.blog.title");
    let rss = word(language, "website.blog.rss");
    let atom = word(language, "website.blog.atom");
    let published = word(language, "website.blog.published");
    frame(
        theme,
        language,
        title,
        blog.description.as_deref(),
        None,
        html! {
            p { a href="/blog" { (back) } }
            h1 { (title) }
            p {
                a href=(format!("/blog/{}/feed", blog.slug)) { (rss) }
                " "
                a href=(format!("/blog/{}/atom", blog.slug)) { (atom) }
            }
            @if let Some(text) = &blog.description {
                p { (text) }
            }
            @if posts.is_empty() {
                p { (empty) }
            } @else {
                ul {
                    @for post in posts {
                        li {
                            a href=(format!("/blog/{}/{}", blog.slug, post.slug)) { (post.title) }
                            @if let Some(at) = &post.published_at {
                                p { (published) " " (at) }
                            }
                        }
                    }
                }
            }
        },
    )
}

/// One post, its tags, the approved comments, and the form that leaves a new one.
pub fn blog_post(
    theme: &str,
    language: &str,
    article: &crate::model::Article,
    notice: Option<&str>,
    puzzle: Option<&crate::captcha::Puzzle>,
) -> String {
    let post = &article.post;
    let back = post.blog_name.as_str();
    let tags = word(language, "website.blog.tags");
    let published = word(language, "website.blog.published");
    let comments = word(language, "website.comment.title");
    let name = word(language, "website.comment.name");
    let message = word(language, "website.comment.message");
    let send = word(language, "website.comment.send");
    let body = ammonia::clean(&post.body);
    let (ask, token) = match puzzle {
        Some(puzzle) => (
            captcha_question(language, puzzle.left, puzzle.right),
            puzzle.token.clone(),
        ),
        None => (String::new(), String::new()),
    };
    let action = format!("/blog/{}/{}/comment", post.blog_slug, post.slug);
    frame(
        theme,
        language,
        &post.title,
        None,
        None,
        html! {
            p { a href=(format!("/blog/{}", post.blog_slug)) { (back) } }
            h1 { (post.title) }
            @if let Some(at) = &post.published_at {
                p { (published) " " (at) }
            }
            @if !article.tags.is_empty() {
                p { (tags) " " (article.tags.join(", ")) }
            }
            div class="rich" { (PreEscaped(body)) }
            @if let Some(notice) = notice {
                p { (notice) }
            }
            section class="comments" {
                h2 { (comments) }
                ul {
                    @for comment in &article.comments {
                        li {
                            p { (comment.author) }
                            p { (comment.body) }
                        }
                    }
                }
                form method="post" action=(action) {
                    label { (name) input name="author" type="text" autocomplete="name" required; }
                    label { (message) textarea name="body" rows="5" {} }
                    label class="unseen" aria-hidden="true" {
                        "website"
                        input name="website" tabindex="-1" autocomplete="off";
                    }
                    label { (ask) input name="captcha" inputmode="numeric" autocomplete="off" required; }
                    input type="hidden" name="captcha_token" value=(token);
                    button type="submit" { (send) }
                }
            }
        },
    )
}
