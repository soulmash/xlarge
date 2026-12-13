+++
id = "attendance.workplace"
module = "attendance"
lang = "en"
title = "Attendance: leave types, the shared device and who is where"
screens = ["attendance.leave_types", "attendance.kiosk", "attendance.presence"]
asks = ["add a leave type", "grant leave with its document", "set up the kiosk badge or PIN", "who is in today"]
+++
**Leave types and allocations**, **Kiosk check-in** and **Who is where today** set attendance up for everybody: what leave a person is granted and why, the shared device people clock in at, and where each person works and who is in now.

## How to do it
1. Open **Leave types** in the **Account** group and press **New leave type**. A **Key** is lowercase letters, digits and underscores and never moves; **Type** is the name people see. Set whether it is **Paid**, whether it **Needs a document**, its **Approvals** (one or two), its **Least days per request**, its **Days a year** and its **Order**, then save.
2. In **Leave types and allocations**, **Grant leave** records what one person is granted of one type in one **Year**: the **Person**, the **Kind**, the **Year**, the **Days** or **Hours**, the **Document** that says why (a birth certificate, a marriage paper, a doctor's report) and a **Note**. Saving the same person, kind and year again replaces that grant.
3. To let somebody use the shared device, a manager opens **Kiosk** in the **Daily work** group and presses **Badge and PIN**: choose the **Person**, then a **Badge** barcode, a **PIN**, or both, and save.
4. At the device, open **Kiosk check-in** and press **Check in or out**. Scan or type the **Badge**, or choose the **Person** and type their **PIN**, and fill the **Place** if you want it on the line. With the person out it is a check-in; otherwise it is a check-out. Today's arrivals and departures are listed below with **Person**, **What**, **When** and **Place**, newest first.
5. A manager opens **Who is where today** in the **Organisation** group. **Where they work** sets one person's **Day** as the exception to their **Weekly place**, which sets the weekday (**1** is Monday). The board counts **In now** and **Absent without notice**, and shows each person's **Place**, **Where it came from**, **Now**, **On leave** and **Absent without notice**.

## Good to know
- The Turkish Labour Law's paid leaves come built in — **Annual leave**, **Sick leave**, **Marriage leave**, **Bereavement leave**, **Maternity leave**, **Paternity leave** and **Breastfeeding leave** — with **Unpaid leave** and **Compensatory leave** beside them. A type's key never moves, and a type is never deleted (**A leave type is never deleted; switch it off instead.**).
- A key that is not lowercase letters, digits and underscores is refused with **A key is lowercase letters, digits and underscores.**; an empty name with **Give the leave type a name.**, more than two approvals with **A leave type takes one or two approvals.**, and a least number of days or days a year outside 0 to 366 with **The least days is between nought and 366.** or **Days a year are between nought and 366.**
- Anyone who may open attendance can open **Leave types** and the **Kiosk**; adding a type, granting leave, setting a badge or PIN and the **Who is where today** board are for a manager and the owner.
- A badge with no PIN is enough; a badge that has a PIN needs it. An unknown badge, a person with no active badge or a wrong PIN writes nothing and is refused with **That badge or PIN is not one this workspace knows.**; a setting with neither a badge nor a PIN for a person who has none yet is refused with **Give a badge, a PIN, or both.**, and a PIN that is not four to twelve digits with **A PIN is four to twelve digits.**
- A day's **Where they work** overrides the **Weekly place**: **Office**, **Home**, **Elsewhere** or **Off**. **Off** says the person is not expected that day, and a weekly place cannot be **Off**. Another place is refused with **Choose the office, home, elsewhere, or off.**, and a weekday outside 1 to 7 with **Give a weekday from 1 (Monday) to 7 (Sunday).**
- The board counts a person as **In now** while their **Now** is **In** or **On a break**, and as **Absent without notice** only on a working day when they were expected, have no line today, have no line left open yesterday and have no approved leave today. **On leave** is approved leave that covers today.
- A grant is replaced when the same person, kind and year is saved again; its **Document** stays unless a new one is chosen. A year outside 2000 to 2100 is refused with **Give a year such as 2026.**, and a document that is not a file this workspace keeps with **There is no such file.**
- A night shift left open yesterday still reads as **In** in the **Now** column this morning.
