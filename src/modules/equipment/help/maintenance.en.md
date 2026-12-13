+++
id = "equipment.maintenance"
module = "equipment"
lang = "en"
title = "Asking for maintenance and planning routine work"
screens = ["equipment.requests", "equipment.request_form", "equipment.move_request", "equipment.plans", "equipment.plan_form"]
asks = ["report a broken instrument", "schedule preventive maintenance every 90 days", "close a repair job when it's done"]
+++
A repair or routine service of an instrument is kept as maintenance work. Routine work gets a plan, and the plan opens the work by itself when it falls due.

## How to do it
1. In the menu, under **Daily work**, open **Maintenance work** and press **Ask for work**.
2. Choose the **Instrument** and type a **Title**. If needed, fill in **Description**, **Kind**, **Priority** and **Assigned to**, then press **Save**.
3. When you start, finish or drop the work, press **Start, finish or cancel**, choose the **Work** and where to **Move to**, and press **Save**.
4. For routine work, open **Maintenance plans** and press **Add plan**.
5. Fill in **Instrument**, **Title**, **Every (days)** and **Next due**, and press **Save**.

## Good to know
- Work moves from New to In progress to Done; it can be cancelled while New or In progress. Work that is done or cancelled does not reopen.
- The start and finish days are not typed; the day each step is taken is written by itself.
- Every hour the product opens **Routine** work for each plan that has fallen due, and never twice for the same due day.
- When a plan's work is done, the next due day counts from the day it was done. Cancelled work does not move the plan on.
- Maintenance work and plans are never deleted.
- A team looks after an instrument. A request that names no team lands on the instrument's team. Parts used while the work is open come off the shelf. An instrument can be assigned to an employee.
