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
    let list = draw::reseller_list("default", "en", "Kadikoy", std::slice::from_ref(&row));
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
    let turkish = draw::reseller_list("default", "tr", "", &[]);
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
