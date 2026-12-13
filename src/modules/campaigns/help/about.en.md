+++
id = "campaigns.about"
module = "campaigns"
lang = "en"
title = "Campaigns: mail to those who said yes"
screens = ["campaigns.list", "campaigns.campaign", "campaigns.consents", "campaigns.sms"]
asks = ["send our new price list to customers", "record that a customer agreed to mail", "why was this address skipped", "what did the campaign bring", "check IYS evidence for an SMS"]
+++
A **campaign** is one e-mail sent to many: the customers of a city, or addresses you type. It goes only to those whose **consent** to be written to you have recorded.

## How to do it
1. Under **Mail consents**, **Record a consent** for each address: the day it was given and how (a box ticked on an order form, a signed paper).
2. Open **Campaigns** in the **Commercial** group and press **New campaign**: a **Title**, the mail's **Subject** and its **Text**, what it **Cost**, its **Purpose**, and when to **Erase personal content**.
3. On the campaign, **Add recipients**: partners of a kind and a city that have an address, or addresses one a line.
4. **Schedule** it for a time. It goes then, once, to those whose consent stands on that day; the others are **Skipped**, each with why.
5. **A lead it brought** names a lead the campaign won; the screen adds up what it brought against what it cost.
6. For marketing SMS, open **SMS campaigns**. Under **İYS consent evidence**, use **Check İYS** for a current answer or **Import İYS evidence** with its reference, status, check time and validity. A send needs approved evidence that is still valid.

## Good to know
- Nothing goes until the owner turns **Sending is on** under **Mail consents**.
- Every mail ends with a link; whoever follows it gets no more campaign mail, from that day.
- Personal campaign rows cannot be read directly. The campaign screens show only the fields they need, and the nightly sweep removes addresses, numbers and message keys at the chosen expiry while anonymous counts remain.
- Erasing consent removes its address. A digest and the consent or withdrawal evidence remain for three years so the objection is still honoured, then that evidence is removed.
- Erasing a customer clears the address, name and partner they left on every campaign recipient and mailing list; the campaign and list counts stay.
- A campaign takes at most a share of the day's mail (a quarter unless the operator says otherwise); the rest waits for the next day, the count on its screen, and the business's other mail still goes.
- SMS campaigns use the business's own communication account and the same purpose and finite expiry. No configured İYS adapter means no marketing SMS. Missing, refused, withdrawn or expired evidence is skipped, and the SMS opt-out list still wins. The old consent flag is only a cache. Transactional receipts do not use this evidence rule.
- A campaign can try two subjects on a sample. After the wait, the subject that was opened more goes to the rest. A tie keeps the original subject.
