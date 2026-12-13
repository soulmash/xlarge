+++
id = "country.about"
module = "country"
lang = "en"
title = "Choosing a country package"
screens = ["country.package"]
asks = ["which country does this workspace use", "load the Turkish chart of accounts"]
+++
A country package is the chart of accounts, the tax rates and the export position a workspace loads. Turkiye (`tr`) is the only package this build loads. Germany is refused until somebody asks for it.

## How to do it
1. In the menu, under **System**, open **Country**.
2. The screen shows the package the workspace chose, or nothing if it has not chosen.
3. Type `tr` and choose **Choose country**.

Choosing `tr` again adds only an account, a rate, an exemption code or a withholding code the package gained since. It does not rename an account the workspace already has. The exemption codes and the withholding fractions are GİB's UBL-TR code list V1.43, dated 2026-07-27.
