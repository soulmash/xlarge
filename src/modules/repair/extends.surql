-- What this module adds to another module's table.
--
-- How many months a product is under warranty from the day it was delivered
-- (spec 094): a fact about repairs, so it lives here, added to `product`,
-- prefixed with this module's key. None where nobody said.
DEFINE FIELD OVERWRITE repair_warranty_months ON product TYPE option<int>
    ASSERT $value = NONE OR ($value >= 0 AND $value <= 120);
