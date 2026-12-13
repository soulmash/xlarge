+++
id = "crm.whatsapp"
module = "crm"
lang = "en"
title = "WhatsApp on the lead and the deal"
screens = ["crm.whatsapp", "crm.lead", "crm.deal"]
asks = ["how do I answer a customer on WhatsApp", "how long can I reply to a WhatsApp message", "who pays for WhatsApp messages", "how do I set up WhatsApp", "why is the send button closed"]
+++
WhatsApp puts a customer's messages on the lead that number belongs to and on the deal that lead opened. A number the workspace does not know becomes a lead in the first stage, with the source **WhatsApp**, and the managers are told once. The same thread does not appear on another deal.

## Setting it up
1. In the menu, under **System**, open **WhatsApp**.
2. The owner turns the switch on and gives this server's public `https` address, and what their Meta app holds: the **Phone number ID**, the **Access token**, the **App Secret** and the **Verify token**.
3. The tokens and the App Secret are sealed with this server's sealing key and never shown again. A server with no sealing key offers no connection. Until the switch is on, nothing is sent and the old **Write on WhatsApp** link stays.

## Who pays
- The workspace pays Meta directly on the WhatsApp Business account it opened. XL does not sell messages and never sends through an account of Yerly's.
- The workspace needs a payment method on its Meta account, or its replies may not be delivered.
- A reply is a service message: since 1 October 2026 the first 1,000 in a month are free per number, and later ones are charged at Meta's rate. The customer's own messages are free.
- Meta can change the rates every quarter. The setup screen links Meta's rate table and quotes no figure of its own.
- Meta requires that the customer gave their number and agreed to be messaged. That agreement is the workspace's duty.

## The 24-hour window
- A reply can go only within 24 hours of the customer's last message. Each new message from them opens the window again.
- The card shows how long is left. When the window is shut, the send button is off and says why. The server checks the window too, so a late send is refused and Meta is not called.
- There are no templates in this version. The business cannot start a conversation from the panel: for a first message, or a customer quiet for over 24 hours, the old **Write on WhatsApp** link opens outside the panel.

## Who wrote
- Meta may name the person by phone number, by a business-scoped user id, or by both. The thread keeps both. A number that arrives later is written onto the same thread and lead, and never opens a second one.
- A reply goes to the user id when the thread has one, else to the number.
- A thread with no number shows the profile name the message carries, and draws no **Write on WhatsApp** link, because that link needs a number.

## Personal data
- The number, the user id, the profile name the message carries, and the text are personal. They are declared, kept in a takeout, and erased with the lead; the lead's title stays.
- The chain records that a message was received or sent, never its words.

Nothing sends on its own. A person presses send. The stage robot and every job are refused.
