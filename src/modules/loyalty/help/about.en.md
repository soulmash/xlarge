+++
id = "loyalty.about"
module = "loyalty"
lang = "en"
title = "How loyalty works"
screens = ["loyalty.programs", "loyalty.cards", "loyalty.codes"]
asks = ["how does a customer earn points", "how do I issue a gift card", "where is a code used"]
+++
A loyalty program says what a customer gets: points for every kuruş spent, a free quantity for a quantity bought, a per cent discount, a gift card or an e-wallet balance.

Issue a card on **Loyalty cards** when a customer joins. A points card follows a customer and earns on every confirmed order and every completed till sale. A gift card or an e-wallet is topped up in whole kuruş and pays at the till.

Issue a code on **Loyalty codes** when a campaign runs. A code that says once only is spent once: the database refuses the second use even if two tills press it at the same moment.

Present a code on a quote, an order or a till sale with `loyalty.apply`. The document's own module writes the discount, and the card's history records what happened.
