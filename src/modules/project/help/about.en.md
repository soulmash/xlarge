+++
id = "project.about"
module = "project"
lang = "en"
title = "Projects, tasks and hours"
screens = ["project.projects", "project.project", "project.task", "project.line", "project.timesheet"]
asks = ["how do I start a project for a customer", "how do I log my hours on a task", "how are a project's hours billed", "why can't I close my project"]
+++
A project is work for a customer: its tasks, the hours people spend on them, and where it stands. Hours not yet billed become a draft sales order at the project's hourly rate.

## Starting a project
1. In the menu, under **Daily work**, open **Projects**.
2. Click **New project**, give it a **Name**, and choose its **Customer** and **Deadline** if it has them.
3. On the project's screen, click a value on its card to correct it: its manager, its **Hourly rate** and the **Service** its hours are billed as.

## Tasks on the board
1. Click **Add task**, name it, and give it to somebody if you know who will do it. They are told on their bell.
2. The board shows **To do**, **Doing** and **Done** side by side; on a phone they are one under another.
3. Click a task to open it. Click its **State** to move it forward or back, or any other value to correct it.

## Logging hours
1. Open **My timesheet** and click **Log hours**, or open the task and click **Log hours** there.
2. Type the **Hours**, in quarters of an hour (1.5 is an hour and a half), the **Day** if it was not today, and a line of what was done.
3. Your hours on one day cannot pass 24. A line is corrected by clicking it: by whoever wrote it on the same day, by a manager or the owner after.

## Good to know
- **Where it stands** shows how many tasks are done, the hours planned against the hours logged by each person, and the tasks past their deadline.
- **Bill hours** turns the hours not yet billed, up to a day, into one draft sales order, a line per task. Billed hours can no longer be corrected. If that order is cancelled, its hours can be billed again.
- Hours on a project a service line opened are different: each timesheet entry becomes its own line on a draft invoice, at that sales line's price, and only once. The project shows what those hours cost against what was invoiced.
- A project cannot be closed while a task is in **Doing**, and a closed project takes no new tasks or hours.
- A service line on a draft sales order can be marked to open a project. Confirming the order opens one project and one task for that line, and each records the other. Any other line opens nothing.
- A task can wait on another task of the same project. It is not marked done while one it waits on is still open, and the wait cannot run in a circle.
- A milestone is a named day on the project. Nothing is billed from it.
- A task can repeat each day, week or month until a day. Marking it done opens the next one.
- A template is a named list of tasks. Applying it fills a project with those tasks, one level of subtask at most.
- A project that names a customer can be shared on the portal. The customer reads the tasks and how many are done, and not the rate or the hours.
