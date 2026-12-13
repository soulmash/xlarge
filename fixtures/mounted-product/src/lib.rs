//! A product outside the xlarge workspace. It mounts expense and tax from
//! this checkout with the door's helper (spec 166). Expense also declares
//! products, partners, sales and invoice (spec 178 A40); those, and the units
//! and currency they need, are carried so their tables exist and their
//! screens stay out.

use xlarge_platform::error::Result;

/// Expense and tax, mounted. What expense declares is carried.
pub fn mounted() -> Result<xlarge_door::mount::Mount> {
    xlarge_door::mount![
        xlarge_module_expense,
        xlarge_module_tax ;
        xlarge_module_uom,
        xlarge_module_currency,
        xlarge_module_partners,
        xlarge_module_products,
        xlarge_module_sales,
        xlarge_module_invoice
    ]
}
