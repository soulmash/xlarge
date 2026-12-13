use super::*;

pub const SUBJECTS: &[SubjectDef] = &[
    SubjectDef {
        action: "website.create",
        kind: "page",
        id: "id",
    },
    SubjectDef {
        action: "website.update",
        kind: "page",
        id: "id",
    },
    SubjectDef {
        action: "website.archive",
        kind: "page",
        id: "id",
    },
    SubjectDef {
        action: "website.restore",
        kind: "page",
        id: "id",
    },
    SubjectDef {
        action: "website.save_blocks",
        kind: "page",
        id: "id",
    },
    SubjectDef {
        action: "website.save_site",
        kind: "site",
        id: "id",
    },
    SubjectDef {
        action: "website.profile_set",
        kind: "site_profile",
        id: "id",
    },
    SubjectDef {
        action: "website.create_category",
        kind: "shop_category",
        id: "id",
    },
    SubjectDef {
        action: "website.update_category",
        kind: "shop_category",
        id: "id",
    },
    SubjectDef {
        action: "website.create_listing",
        kind: "shop_listing",
        id: "id",
    },
    SubjectDef {
        action: "website.update_listing",
        kind: "shop_listing",
        id: "id",
    },
    SubjectDef {
        action: "website.create_delivery",
        kind: "delivery_method",
        id: "id",
    },
    SubjectDef {
        action: "website.update_delivery",
        kind: "delivery_method",
        id: "id",
    },
    SubjectDef {
        action: "website.add_wish",
        kind: "wish",
        id: "id",
    },
    SubjectDef {
        action: "website.drop_wish",
        kind: "wish",
        id: "id",
    },
    SubjectDef {
        action: "website.tell_when_in_stock",
        kind: "wish",
        id: "id",
    },
    SubjectDef {
        action: "website.create_blog",
        kind: "blog",
        id: "id",
    },
    SubjectDef {
        action: "website.update_blog",
        kind: "blog",
        id: "id",
    },
    SubjectDef {
        action: "website.create_tag",
        kind: "blog_tag",
        id: "id",
    },
    SubjectDef {
        action: "website.update_tag",
        kind: "blog_tag",
        id: "id",
    },
    SubjectDef {
        action: "website.create_post",
        kind: "blog_post",
        id: "id",
    },
    SubjectDef {
        action: "website.update_post",
        kind: "blog_post",
        id: "id",
    },
    SubjectDef {
        action: "website.moderate_comment",
        kind: "blog_comment",
        id: "id",
    },
    SubjectDef {
        action: "website.create_forum",
        kind: "forum",
        id: "id",
    },
    SubjectDef {
        action: "website.update_forum",
        kind: "forum",
        id: "id",
    },
    SubjectDef {
        action: "website.ask",
        kind: "forum_question",
        id: "id",
    },
    SubjectDef {
        action: "website.reply",
        kind: "forum_answer",
        id: "id",
    },
    SubjectDef {
        action: "website.vote",
        kind: "forum_vote",
        id: "id",
    },
    SubjectDef {
        action: "website.accept_answer",
        kind: "forum_question",
        id: "id",
    },
    SubjectDef {
        action: "website.moderate_question",
        kind: "forum_question",
        id: "id",
    },
    SubjectDef {
        action: "website.moderate_answer",
        kind: "forum_answer",
        id: "id",
    },
    SubjectDef {
        action: "website.create_posting",
        kind: "job_posting",
        id: "id",
    },
    SubjectDef {
        action: "website.update_posting",
        kind: "job_posting",
        id: "id",
    },
    SubjectDef {
        action: "website.create_pickup",
        kind: "pickup_point",
        id: "id",
    },
    SubjectDef {
        action: "website.update_pickup",
        kind: "pickup_point",
        id: "id",
    },
    SubjectDef {
        action: "website.choose_collect",
        kind: "collect_choice",
        id: "id",
    },
    SubjectDef {
        action: "website.create_mail_template",
        kind: "mail_template",
        id: "id",
    },
    SubjectDef {
        action: "website.update_mail_template",
        kind: "mail_template",
        id: "id",
    },
];
