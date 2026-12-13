-- What the ledger adds to another module's tables (spec 027).
--
-- A tax rate names the ledger account its VAT goes to: 391 calculated VAT for
-- a sale rate, 191 deductible VAT for a purchase rate (docs/invariants.md 209,
-- 210). Worked out from the rate's side, so every rate already there names
-- one the moment the ledger is granted, and the field exists only where it
-- is. Where a workspace sends VAT instead is its posting profiles' to say.
DEFINE FIELD OVERWRITE accounting_account ON tax COMPUTED
    IF side = 'sale' THEN '391' ELSE '191' END;
