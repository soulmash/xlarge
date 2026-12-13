-- Once a workspace chooses a country, an invoice exemption must come from
-- the dated list that package loaded. Without a chosen country, the old seeds
-- and their export exemption keep working.
DEFINE EVENT OVERWRITE country_exemption_on_invoice_line ON TABLE invoice_line
    WHEN $event IN ["CREATE", "UPDATE"]
         AND $after.exemption_code != NONE
         AND array::len((SELECT VALUE id FROM country_exemption LIMIT 1)) > 0
         AND array::len((SELECT VALUE id FROM country_exemption
                          WHERE code = $after.exemption_code LIMIT 1)) = 0
    THEN { THROW '{"code":"invoice.not_an_exemption","field":"exemptionCode"}' };

DEFINE EVENT OVERWRITE country_exemption_on_fiscal_position ON TABLE fiscal_position
    WHEN $event IN ["CREATE", "UPDATE"]
         AND $after.exemption_code != NONE
         AND array::len((SELECT VALUE id FROM country_exemption LIMIT 1)) > 0
         AND array::len((SELECT VALUE id FROM country_exemption
                          WHERE code = $after.exemption_code LIMIT 1)) = 0
    THEN { THROW '{"code":"invoice.not_an_exemption","field":"exemptionCode"}' };

DEFINE EVENT OVERWRITE country_exemption_on_fiscal_position_tax ON TABLE fiscal_position_tax
    WHEN $event IN ["CREATE", "UPDATE"]
         AND $after.exemption_code != NONE
         AND array::len((SELECT VALUE id FROM country_exemption LIMIT 1)) > 0
         AND array::len((SELECT VALUE id FROM country_exemption
                          WHERE code = $after.exemption_code LIMIT 1)) = 0
    THEN { THROW '{"code":"invoice.not_an_exemption","field":"exemptionCode"}' };
