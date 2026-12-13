+++
id = "manufacturing.operations"
module = "manufacturing"
lang = "en"
title = "Operations, load and what a batch was made from"
screens = ["manufacturing.order", "manufacturing.load"]
asks = ["how do I record how long an operation took", "which work centre is overloaded next week", "which raw material batch went into this batch"]
+++
An order's operations are recorded one by one where the work is done, the work centres' load shows the coming two weeks, and a batch's screen shows what it was made from and what it went into.

## Recording operations
1. On a confirmed order, click **Start an operation** and give its line. Starting the first starts the order.
2. When it is finished, click **Operation done** with the line and the **Minutes taken**. An operation not needed is skipped with **Skip an operation**.
3. The order is not completed while an operation is started and not done. The operations' cost uses the minutes really taken; a skipped one costs nothing.

## The load
- **Work centre load** shows, for each centre and each day of the next two weeks, the minutes the open orders plan there beside the minutes it has a day. A day over is marked.

## What a batch was made from
- On a batch's screen, **Made from** lists the batches its order used, down as far as those were made here, and **Went into** lists the batches it was used in. Scanning a batch's code opens that screen.
