//! The public reseller list (spec 179). A city filter, a page, no map, no price.

use xlarge_module_website::draw::{self, ResellerShown};

#[test]
fn the_list_filters_by_city_and_the_page_names_the_level() {
    let row = ResellerShown {
        id: "pier",
        name: "Pier Supply <script>",
        city: "Kadikoy",
        tier: "gold",
    };
    let list = draw::reseller_list("default", "en", "Kadikoy", std::slice::from_ref(&row), None);
    assert!(list.contains("Resellers"), "{list}");
    assert!(list.contains("action=\"/resellers\""), "{list}");
    assert!(list.contains("name=\"city\""), "{list}");
    assert!(list.contains("value=\"Kadikoy\""), "{list}");
    assert!(list.contains("href=\"/resellers/pier\""), "{list}");
    assert!(list.contains("Pier Supply &lt;script&gt;"), "{list}");
    assert!(list.contains("Gold"), "{list}");
    assert!(!list.contains("<script"), "{list}");
    assert!(!list.contains("iframe"), "{list}");
    assert!(!list.contains("map"), "{list}");
    assert!(!list.contains("kurus"), "{list}");
    assert!(!list.contains("after="), "nothing comes after: {list}");
    let turkish = draw::reseller_list("default", "tr", "", &[], None);
    assert!(turkish.contains("Bayiler"), "{turkish}");
    assert!(turkish.contains("Listelenen bayi yok."), "{turkish}");
    let page = draw::reseller_page("default", "de", &row);
    assert!(page.contains("Pier Supply &lt;script&gt;"), "{page}");
    assert!(page.contains("Stufe"), "{page}");
    assert!(page.contains("Gold"), "{page}");
    assert!(page.contains("Stadt"), "{page}");
    assert!(page.contains("Kadikoy"), "{page}");
    assert!(page.contains("href=\"/resellers\""), "{page}");
    assert!(!page.contains("<script"), "{page}");
    assert!(!page.contains("iframe"), "{page}");
}

#[test]
fn a_list_with_more_links_to_the_rest_of_the_same_city() {
    let row = ResellerShown {
        id: "pier",
        name: "Pier",
        city: "Kadıköy",
        tier: "gold",
    };
    let rows = std::slice::from_ref(&row);
    for (language, more) in [("en", "More"), ("tr", "Devamı"), ("de", "Weitere")] {
        let list = draw::reseller_list(
            "default",
            language,
            "Kadıköy",
            rows,
            Some("4:pierPier & Co"),
        );
        assert!(
            list.contains("/resellers?city=Kad%C4%B1k%C3%B6y&amp;after=4%3ApierPier%20%26%20Co\""),
            "{list}"
        );
        assert!(list.contains(&format!(">{more}</a>")), "{list}");
    }
}
